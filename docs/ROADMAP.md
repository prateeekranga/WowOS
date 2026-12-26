# WowOS roadmap

What is done, what is next, and what "done" means at each step. How the program works is in
[ARCHITECTURE.md](ARCHITECTURE.md).

Status key: **done** (built and checked as far as the row says), **written** (built and held by tests,
never run in the real program), **partly**, **next**, **later**. Where a row says "tried by a script
in the real program", a script drove the real program on one computer with one display. Last updated
2026-12-26.

A note on "checked": so far every check has been automated or made by driving the program from a
script, on one computer. Nobody has yet sat at a desktop and used it with a mouse and keyboard
for a day. That holds for the later choices as well (the looks of the dock and the menu bar, the Today
tab, the App Grid as a window, Search with a preview, the styles, the folder of pictures). Doing it is
the first item below.

## Now

| Item | Status |
|---|---|
| Use it by hand: pointer, keyboard focus, launching and switching apps, dragging in the dock, power actions, start at sign-in | next |
| Try the new choices by hand. A script has tried them in the real program (one computer, one display): the four looks of the dock at three edges, the bar in two rounded pieces, the Today tab, the App Grid as a window, Search with a preview and with learning, the styles, a settings file saved and loaded, a folder of pictures (without touching the desktop). Nobody has used them by hand. A folder as a slideshow on a real desktop, and a new picture every day over midnight, have not been seen at all. What was changed after those runs has been held by tests and looked at in a browser, and has not been run in the real program at all: the dock kept inside the display, the list of Search that ends above the dock, the App Grid on a low display, panels held to the room beside what opened them, and in the Settings window the rows that appear only when they apply, the Magnification and Mark open apps rows, the line after Save and Load and the order of the Wallpaper page | next |
| Work through the list of ways out in [CONTRIBUTING.md](../CONTRIBUTING.md#changes-to-taking-over-the-taskbar) with the taskbar hidden | partly: quitting and a forced end are checked, the rest is not |
| Run the setup program for the first time, in a virtual machine or a spare account ([how](INSTALLER.md#trying-it-for-the-first-time)) | next |
| Try it on a computer with two or more displays: the second one's own taskbar, displays of different scale, plugging one in and pulling it out, a full-screen app on one of them, a wallpaper of its own on each | next |
| Choose the product name and the licence | next |

## Milestone 0: foundations

Status: **done**

| Item | Status |
|---|---|
| Builds on a machine without Microsoft's Build Tools | done |
| Memory cost of the web interface measured; one shared renderer chosen | done |
| Workspace: core crate, program, interface, development scripts | done |
| Stand-in core and stage: every surface runs in a plain browser | done |
| Probe: displays, windows, apps, icons, glass, status, taskbar, shortcuts | done |
| Test switches in development builds: a slow disk, a silent server, a page that fails, and a dry run that touches no other program | done |
| Builds with Microsoft's Build Tools | compiles and passes the tests on GitHub's machines; a release build and a start of the program not yet tried |
| Continuous integration | done: runs on every push and pull request since 26 December 2026 |

## Milestone 1: a safe shell

Status: **partly**

WowOS can take the taskbar's place and always give it back.

| Item | Status |
|---|---|
| Modes: in the taskbar's place (a plain start), beside it (`--beside`), safe | done |
| Show Windows Taskbar in the logo menu, for now, and Hide Windows Taskbar | partly: an earlier form of the two lines, which changed the switch, was tried by a script on the real desktop. That they now show it only for the moment, that the next start hides it again, and that Search offers them too, is held by tests |
| A second start from another folder asks whether to quit the copy that runs | written: the rule is held by tests, the question has not been answered by anyone yet |
| Hiding the taskbar as a recorded, undoable change at a plain start; giving it back on quit | done, in a few short runs on one computer |
| Hiding the taskbar from Settings after a start with `--beside`: tried for 20 seconds first, then Keep or Put It Back, and back by itself without an answer | written: the clock and every decision are tested without a desktop, not yet tried on a real one |
| Screen space kept for the bar and dock, beside the taskbar and in its place; free again at once after a forced end | done |
| Guard program (`wowos-guard.exe`, not the shell's child) that puts everything back after a forced end | done; tried with the taskbar hidden and the whole process tree ended |
| Sign-in entry, restore at next start, `--restore-taskbar` | written; exercised without changing a desktop |
| Quitting from outside with `--quit`, for scripts and the setup program | done |
| Restore on sign-out and shutdown; hide again after Explorer restarts | written |
| Leaves the taskbar alone, and says why, when it is not at the bottom | written |
| Takes the taskbar only once the bar and dock are on screen; a start that cannot finish ends with a message | done |
| Recovers when a page of the web engine fails, and gives up cleanly when the engine itself does | done, without the taskbar hidden |
| What the web engine writes down about a crash is not sent to Microsoft and not kept | done |
| Ends within 15 seconds whatever is stuck: disk, Explorer, a media player | done, with a disk made slow on purpose |
| More than one display: a menu bar and room for it on each, what is opened appears where it was asked for, and only the display that an app fills is left to it | done; tried with pretend displays on a computer that has one, not yet with real ones |

Done when: quitting, ending the process by force, ending the guard and then the process,
restarting Explorer, and signing out each leave the taskbar, its auto-hide setting and the usable
screen area exactly as the person had them, on each supported version of Windows.

## Milestone 2: menu bar

Status: **done**

| Item | Status |
|---|---|
| Glass from the wallpaper, text colour that follows it | done |
| Glass of two kinds, liquid (bent along its edge) and frosted, in five strengths, with a limit that keeps text readable over any wallpaper; an accent colour that every page follows | written: held by tests in both languages and tried on the stage in a browser, not yet judged in the real program |
| Glass when the picture of the wallpaper cannot be read at once, is on a network place or is kept online only: from Windows' own copy, and tried again if there is none | written: held by tests, not tried with a real network place or an online-only picture |
| Logo menu: About, Settings, App Grid, All Windows, a switch to dark or light mode, Show Desktop, Windows Settings, Task Manager, Sleep, Restart, Shut Down, Lock Screen, Sign Out, Quit | done; the actions on the session have been checked by reading and unit tests only |
| Name of the app in front, with its windows, Hide, Hide Others, Keep on Top, Quit | done; Hide Others has been checked by reading and unit tests only |
| File, Edit, View and Help menus that send each command's usual shortcut | written: no shortcut has been sent to a real app yet |
| Window menu: Minimise, Zoom, halves of the screen, next display | done; "next display" has been checked with one display only |
| Status area: clock and date in the regional format of Windows, battery, network, volume, input language | done |
| The date in five forms, on one line or under the time (two lines) | written: held by tests and tried on the stage in a browser. The two lines were tried by a script in the real program |
| The menu bar in two shapes: full width, or two rounded pieces (the gap between them belongs to the bar, so a click there does not reach the window behind) | done; tried by a script in the real program, the click in the gap too |
| Choices for the menu bar: which symbols show, the battery percentage, the space between symbols, six logos and what a click on the logo opens, a right-click menu on the bar with a check for each symbol; when the bar is too narrow the title of what plays goes first, then the app's menus from Help backwards | written: held by tests and tried on the stage in a browser, not yet seen in the real program |
| A second press on a title or symbol closes its panel, and moving to the next title opens that menu: the bar is kept in front of the panel that hangs under it | written: held by tests and the stand-in, not yet tried in the real program |
| On every display, or on the main one only | done; tried with pretend displays |
| Hides while an app uses the whole display | done |
| Solid colour when a window is maximised under the bar | later; the page can draw it, but the core never names a colour to draw |
| Notification-area icons from other apps | later |

## Milestone 3: dock

Status: **partly**

| Item | Status |
|---|---|
| Pinned and running apps with correct identity and icons, running dots, attention marks | done |
| Magnification, labels, launch bounce | done |
| Click to launch, bring forward, step through an app's windows or minimise; right-click menu with New Window, Keep in Dock, Hide, Quit | done |
| What a click does on an app with several windows (go to the next, or choose from all windows), and a middle click (nothing, a new window, close its windows); Remove from Dock in the menu of WowOS's own icons | written: held by tests, not yet tried in the real program |
| Force Quit, with a question first | done for apps that answer; not yet tried on one that hangs |
| An app that cannot be started: its icon shakes and the dock says so, instead of Windows' error box | done |
| Files, App Grid, Downloads and Recycle Bin items | done |
| A click on Downloads shows its newest files, with pictures of what is in them | done; checked with files made for the test, not yet by hand |
| Folders of the person's own in the dock, between the thin line and Downloads, 20 at most: dragged there from File Explorer, or chosen with Add Folder…; moved, taken out again, found in Search | done; checked in the real program with folders made for the test, with rehearsed drags and a scripted pointer, and with a script that worked Windows' own folder window. That Search finds them has only been checked in tests of its page. Not yet with a real drag, and not by hand |
| A click on one of those folders shows its newest files, as for Downloads; files dropped on one go into it; one that has gone from the disk keeps its place and says so when clicked | done; checked in the real program with folders and files made for the test and a rehearsed drag, not yet by hand |
| Starts with the taskbar's pinned apps on first run | done |
| Size and magnification settings | done |
| Four looks of the dock (Shelf, Capsule, Ledge, Bare), each a set of five settings (the panel, its distance from the edge, roundness, space between icons, glass), and each of the five alone | done; tried by a script in the real program, the four looks at three edges |
| The Today tile, an icon that shows today's date and opens the calendar (off at first) | done; tried by a script in the real program |
| Marks under open apps (none, a dot, a dash, a dot for each window, as one row; the accent colour or light and dark; with the look Bare, which has no panel, each mark has one nearly whole ring of the opposite shade); magnification as one row (Off, Subtle, Large, Custom) whose two sliders show only for Custom; how long the pointer rests before a hidden dock comes and how long it stays after the pointer leaves; where each of WowOS's own icons stands, or whether it is there | written: held by tests, not yet seen in the real program |
| Drag to reorder, drag out to remove; Move Left and Move Right in the menu, or Move Up and Move Down | done; checked with a scripted pointer, not yet by hand |
| Hiding itself: never, when a window covers it, always | done; checked with a scripted pointer, not yet by hand |
| Programs on a server that does not answer never hold up the dock | done |
| Drop files on an app to open them with it, or on Downloads, a kept folder or the Recycle Bin; hold them over an app to bring its windows forward | done; checked with rehearsed drags, not yet with a real one |
| With several displays: on the main one, or on the one where the pointer is held against the edge | done; tried with pretend displays and a scripted pointer |
| The windows of an app as live pictures next to its icon, when the pointer rests on it: click to go to one, or close it | done; checked with a scripted pointer, not yet by hand |
| At the bottom, or on the left or right side, with room kept free for it there | done; checked with a scripted pointer and with pretend displays, not yet by hand |
| Smaller icons when there are more of them than fit | done |
| App icons on tiles of one shape and size, or as they are | done: held by tests, looked at one by one in pictures of all the apps of one computer, and tried by a script in the real program, there and back |
| Icons down to 16, less than the 24 that can be chosen, where even those do not fit (a low display, large text); a magnified dock lowers its magnification where it would pass the ends of the display, and a dock with room is left as it is | written: held by tests and tried on the stage in a browser, not yet seen in the real program |
| Without a mouse, what only the menus of the bar and the dock have today: rows in Search for New Window, Show All Windows and taking a folder out of the dock; a list in Settings for the order of the dock; Force Quit, Keep on Top and Hide Others | later |
| A dock on every display at once | later |

## Milestone 4: search, app grid, all windows, previews of files

Status: **partly**

| Item | Status |
|---|---|
| Search: apps, open windows, pages of Windows Settings and of WowOS's own, calculator, actions, web search | done |
| Search: three tools of Windows that are in no list of apps (Device Manager, Disk Management, Advanced System Settings) | written: held by tests, none has been opened from Search yet |
| Files and folders by name, from Windows' own index | done |
| Unit conversion | done |
| What the bar and dock offer, for people who use the keyboard only | partly: what only their menus have is in Milestone 3 |
| Search on a shortcut, with a choice of shortcuts and a note when another app holds one | done |
| The shortcuts are left to a game that has the display, and one that another app held is asked for again | written: held by tests, not yet tried with a real game |
| Search on the Windows key, with every Win+key shortcut left alone | written |
| Search with a preview beside the list: the first lines or a picture of the selected file, its kind and size (nothing is read from a server or from a file kept online only) | done; tried by a script in the real program |
| Search: size, place on the screen, rows of results, each kind of result on or off, WowOS's own settings found by name, the web with one of six engines or an address of one's own | written: held by tests and tried on the stage in a browser. The web switched off was tried by a script in the real program |
| Search: the list shows whole rows only, as many as fit above the end of the window and above a dock along the bottom, and "No results" is not said while files are still to answer | written: held by tests and tried on the stage in a browser, not yet seen in the real program |
| Search learns what is opened and shows it first, and can show it before anything is typed; off at first, kept on this computer, cleared with Forget | done; learning on and off tried by a script in the real program |
| App Grid: pages of apps over the blurred wallpaper, type to filter, keyboard navigation | done |
| App Grid: an order of its own, folders, an app dropped on the dock stays there; all of it also from the keyboard | done; checked with a scripted pointer, not yet by hand or with a finger |
| App Grid as a window in the middle of the screen, in four icon sizes, opening at the page that was left | done; tried by a script in the real program |
| App Grid on a display too low for one row of icons: the sheet comes as near as 8 pixels to the edges and the icons are made smaller, down to 40 | written: held by tests and tried on the stage in a browser, not yet seen in the real program |
| App Grid: the number of columns and rows, names under the icons or not, a plain colour behind them, how dark the wallpaper behind is, the dock kept in view | written: held by tests and tried on the stage in a browser |
| An app hidden from the App Grid (Search still finds it) and shown again in Settings | done; tried by a script in the real program |
| All Windows: every open window, or those of one app, as live pictures that glide from where the windows are | done; checked with windows made for the test and with scripted keys |
| All Windows and the windows of the app in front on a shortcut each | done; Windows gives us the ones we suggest, but none has been pressed yet |
| App Switcher: Alt+Tab goes from app to app, the one used last first, with a sheet of icons while Alt is held; off until it is switched on | partly: held by tests. A script has opened the sheet in the real program, moved the choice and put it away in every way there is, with the steps played from inside a development build. Nobody has pressed Alt+Tab itself in the real program yet, nor has it brought an app forward there |
| A double click where one is enough (menus, Search, App Grid, All Windows, the newest files): the second click does not reach the window behind | done; checked by asking Windows what the second click would hit, not yet with a real mouse |
| Screen Corners: the pointer pushed into a corner shows the windows or the desktop, opens the App Grid or Search, or locks the screen | done; checked with a scripted pointer, not yet by hand |
| Quick Preview: Space on a file in File Explorer or on the desktop shows it large, and the arrow keys go on to the next | done; checked in a folder window of the test's own, with files that a script chooses. Nobody has pressed the key itself there yet |
| Quick Preview from Search and from the newest files of Downloads or of a folder kept in the dock | done; checked with files made for the test, with scripted keys and with clicks sent to our own windows, not yet by hand. A kept folder has the same list and the same code as Downloads, and has not been tried on its own |
| Menus, panels, Search, the App Grid and Quick Preview fade when they are closed | done: held by tests, and measured by a script in the real program for a menu, the Control Hub, Search and the App Grid, closed and opened again in the middle of the fade as well; Quick Preview only in a browser |
| Currency conversion (needs a source of rates, so a network request the person agrees to) | later |

## Milestone 5: control hub and today

Status: **partly**

| Item | Status |
|---|---|
| Control Hub: volume, brightness, now playing, light and dark, battery and network state | done for showing them; changing them has been checked by reading and unit tests only |
| Readings of the processor and the memory, looked at only while the Control Hub shows them | written: checked by tests and with the stand-in, not yet read on a real hub |
| The Control Hub in four looks (Tiles, List, Board, Rings), with a choice of its parts and its quick switches | written: checked by tests and on the stage in a browser. A script has opened the four looks in the real program, with the Today tab; nobody has used them. The choice is made on the page Control Hub of the Settings window |
| Today: calendar month, as a panel of its own or as a tab of the Control Hub, with the menu bar lighting the symbol or the clock of the page that shows | done; the tab tried by a script in the real program, in each of the four looks |
| A panel never higher than the room beside what opened it, with the rest scrolling: the Control Hub, Today as a panel of its own, the newest files | written: held by tests and tried on the stage in a browser, not yet seen in the real program |
| Switches for Wi-Fi and Bluetooth, with a way to Windows' own pages for them | written: what they show is checked, switching has not been tried yet |
| Keep Awake | written: Windows takes the request; it has not been left on for longer than a moment |
| Where sound comes out, and how loud each app is | written: the lists are checked, changing something in them has not been tried yet |
| Focus: no notifications for a while | later; Windows describes no way for an app to switch it on |
| Events from subscribed calendars, weather (opt-in), world clocks | later |
| Notifications | later |

## Milestone 6: settings, packaging, first release

Status: **partly**

| Item | Status |
|---|---|
| Settings window: General, Appearance, Wallpaper, Menu Bar, Dock, Search, App Grid, Control Hub, Screen Corners, Keyboard Shortcuts, About | done |
| Settings survive a disk that is slow or refuses for a while, and say so when it does | done |
| Settings window: find a setting (its index is loaded when the field is first used), Reset This Page and an Undo that also works after the window is closed, opening at a row; a row that cannot be used is dimmed and says what to choose to use it; a row that applies only to one state (the sliders of Custom magnification, Another One, the rows of a folder of pictures) is left out in the others and found through the row that brings it back | written: checked by tests and on the stage in a browser, not yet used in the real program |
| Six styles on the page Appearance (As It Comes, Clear Day, Ink, Paper, Quiet, Large) that set the glass, the colours, the menu bar, the dock and the Control Hub together, and the wallpaper too if the person ticks it; one Undo takes a style back | done; tried by a script in the real program, with one Undo. What Quiet sets (a dock with no panel that hides while a window covers it), the pictures on the cards and their arrow keys are held by tests and were looked at in a browser only |
| Save Settings and Load Settings on the page General: the looks, sizes, colours and choices in one file, to keep or to give to another computer. The wallpaper, the apps in the dock, what starts with Windows and a few choices that stay on this computer are neither saved nor loaded. A load can be taken back with one Undo. A line says that the settings were saved or loaded and, when values were left out, that those choices stay on this computer | done; saved, loaded and undone by a script in the real program. That line is held by tests and was looked at in a browser only |
| The settings file in version 2, read value by value when it cannot be read whole; a file of version 1 is kept once, and an older WowOS does not overwrite a newer file | written: checked with files made for the test |
| A painter for WowOS's own pictures (`crates/wowos-paint`): eight designs, by arithmetic alone, the same bytes for the same order, with the colours turned by any hue. All eight are offered on the Wallpaper page: Haze, Ridges, Silk, Cut Paper, Ribbons, Clear Night, Shallows and Sands | done: held to numbers written down; a script had the real program draw the designs without touching the desktop. The same bytes on every computer has been compared between two builds on one computer only |
| WowOS's own wallpaper: the offered designs put on the desktop from the Wallpaper page, with the old picture kept and put back, a turn of the colours, one picture on every display or one drawn for each, a new picture every day after midnight, copies saved into Pictures\WowOS, and the old picture put back by the uninstaller before the data goes | partly: tried once on a real desktop with one display and a picture as the background, where the design followed dark mode and the picture from before came back. A plain colour, Windows' own slideshow or Spotlight as the picture from before, several displays, the change over midnight and the uninstaller's errand are held by tests only |
| A folder of the person's own pictures as the wallpaper, shown by Windows' own slideshow (every 30 minutes, hour or day; shuffled or not; filled or fitted). WowOS only starts it and never copies or changes a picture; the uninstaller ends it and puts back what was there before | written: held by tests; a script tried choosing a folder in the real program with a dry run that touches no desktop. It has not been seen as a slideshow on a real desktop |
| English strings in tables (one for every window, and tables that only the Settings window loads), ready for other languages | done |
| Start at sign-in | written |
| A short welcome at the very first start, in Settings: four steps for the look, the keys and what to switch on; shown again from About or with `--welcome`; it waits while a game or a film has the whole display, and does not take the keyboard from a program the person is typing in | partly: checked by tests. A script has opened it in the real program and gone through its four steps; that it comes by itself at a first start is only held by tests |
| Per-user setup program; it asks a running WowOS to quit, and removing WowOS gives the taskbar back | written: it builds, and has never been run |
| Accessibility: names and states for screen readers, contrast themes, reduced motion, keyboard reach, and surfaces that give way on a low display with large text | partly: checked in a browser's accessibility tree and on pages as small as a display with large text, not yet heard with a screen reader or tried with large text in Windows |
| Third-party licence list shipped with the program, made and checked by a script | done |
| Release builds that do not contain the builder's user name | done |
| Licence for WowOS itself | next |
| Signed builds | later |

## After the first release

Roughly in order of value for effort:

1. Peek: a window shown in its place while the pointer is on its picture next to the dock. (It is not the preview of a file
   beside Search's list, which exists.)
2. Screenshots on a shortcut, with a floating thumbnail.
3. Dragging a file out of the list of newest files that opens at the icon of Downloads or of a kept folder, to put it somewhere else.
4. Notification-area icons from other apps in the menu bar.
5. A minimise animation into the dock for windows WowOS minimises itself.
6. Live wallpapers and desktop widgets.
7. A native renderer for the menu bar and dock, to bring memory well under 100 MB.
8. Live glass that shows the windows behind it.

## Not planned

- Replacing Explorer as the Windows shell.
- Anything that needs code loaded into other programs.
- Bundling fonts, wallpapers, sounds or icons made by others unless their licence allows it.
