# WowOS architecture

WowOS is a desktop layer for Windows 11 (22H2 and later). It puts a menu bar at the top of the
screen and a dock at the bottom or at one side, and adds search, an app grid and a few panels. It
runs beside Explorer and does not replace it.

This document describes the program as it is built today and says why it is built that way.
Where something is planned but not built, it says so. The order of work is in
[ROADMAP.md](ROADMAP.md), and how to build and test is in [CONTRIBUTING.md](../CONTRIBUTING.md).

The program is called WowOS since version 0.4.0. Before that it went by the working name Oriel, which is still to be found
in a few places on purpose: see [Names](#names).

**Contents**

- [Ground rules](#ground-rules) and [the stack](#the-stack)
- [What runs](#what-runs), [repository layout](#repository-layout), [starting and ending](#starting-and-ending)
- [Surfaces](#surfaces), [other apps and their windows](#other-apps-and-their-windows), [icons](#icons),
  [Search](#search), [glass](#glass), [the painter](#the-painter), [the wallpaper](#the-wallpaper)
- [State and messages](#state-and-messages), [settings](#settings),
  [taking the taskbar's place](#taking-the-taskbars-place)
- [Data on disk](#data-on-disk), [privacy and security](#privacy-and-security),
  [performance](#performance), [names](#names), [building and checking](#building-and-checking)

## Ground rules

These decide most of the design. When two goals conflict, the earlier rule wins.

1. **The desktop is always recoverable.** WowOS can change three things that belong to the person:
   whether the taskbar hides, how much of the screen other windows may use, and the desktop picture.
   Each change is recorded before it is made. The first two are undone on quit, on a crash, on being
   ended by force, and at the next sign-in if all else failed. The picture is changed only after the
   person has chosen a design or a folder of their own pictures, and stays when WowOS ends; what was
   there before is put back when the person asks, and by the uninstaller (see [The wallpaper](#the-wallpaper)).
2. **No code in other programs.** Nothing is loaded into Explorer or into apps, nothing is
   patched, and no administrator rights are used. A feature that would need any of those is left
   out.
3. **The interface never waits.** Anything that can be slow (Explorer, icons, the disk, other
   apps' windows, a server that has gone away) runs on a thread of its own, and nobody waits for
   such a thread without a limit.
4. **Light when idle.** Work happens when something changes. The few things that must be checked
   on a timer are checked once a second or less often, with one exception noted under
   [Clicks pass through](#clicks-pass-through-the-empty-part-of-the-dock).
5. **Original work.** Our own code, drawings, names and words. See [ASSETS.md](ASSETS.md).

## The stack

| Layer | Choice | Version in use |
|---|---|---|
| Core | Rust, edition 2024 | 1.90 or later |
| Windows API bindings | `windows` crate, the same version Tauri uses so it is compiled once | 0.62 |
| Windowing and web host | Tauri 2 (wry, tao) | 2.13 |
| Web engine | WebView2, the runtime that is part of Windows 11 | |
| Interface | Svelte 5, TypeScript, Vite; tests with Vitest | 5.63, 7.1, 8.4, 5.1 |

`webview2-com` is a direct dependency for two reasons: to start the one engine that all windows
share, and to hear of its failures. It must stay at the version Tauri uses. When Tauri moves to a
newer one, the build fails until this line follows.

### Why the interface is web content, and what that costs

A shell has many rich surfaces: search, an app grid, panels with sliders, a settings window.
Building them as web content is several times faster than drawing them by hand, they are
readable by screen readers without extra work, and the whole interface can be developed in an
ordinary browser against a stand-in core.

The cost is memory. The web engine has a fixed cost that does not depend on what is shown, and by
default each window adds a renderer process of its own. Two decisions keep that in check:

- **All surfaces share one engine and one renderer.** The engine is started once, before the first
  window is made, and every window is given it (`engine::start`). One of its arguments,
  `--process-per-site`, has a single process draw all our pages. The price is one shared script
  thread, so no surface may run long tasks: heavy work belongs in the core. The exception is the frame
  in which Quick Preview shows a film or a PDF. It has [a process of its own](#a-look-at-a-file-with-the-space-bar)
  for as long as it is there.
- **Windows exist only while they are useful.** The main display's bar, the dock, one panel window and
  one for the previews exist from the start, and the bars of other displays for as long as there are such
  displays. The App Switcher has a window for as long as it is switched on. Search, the App Grid and All
  Windows are created the first time they are opened and destroyed after three minutes unused. Quick Preview's
  is made when it is first needed and then kept, because it costs nothing that shows. Settings is an ordinary
  window that is destroyed when closed. Whatever is hidden is told to stop rendering.

The figures are under [Performance](#performance). The engine's fixed cost is the reason a native
renderer for the two always-visible surfaces is on the roadmap. The core does not depend on Tauri
or on anything web, so that renderer can be added without touching it.

## What runs

```
wowos.exe                    the shell: the core and the host of the interface
wowos-guard.exe <pid>        started by the shell when it hides the taskbar: puts it back if the shell dies
wowos.exe --restore-taskbar  run by hand, or by Windows at the next sign-in after a failure
wowos.exe --restore-wallpaper  run by the uninstaller, or by hand: puts back the picture that the desktop had before
wowos.exe --quit             run by hand or by the setup program: asks the running copy to quit, and waits
msedgewebview2.exe (6)       the web engine: browser, GPU, network, storage, crash handler, one renderer;
                             up to three more while Quick Preview shows a film, a sound, a drawing or a PDF
```

### Threads

The main thread draws and never waits. Whatever can wait has a thread, and every such thread is
named, so a debugger shows at a glance who is stuck.

**Always there:**

| Thread | Owns | May wait on |
|---|---|---|
| main | The windowing event loop and every web window. Short commands from the interface run here; the ones that may wait on another program, on Windows or on the disk do not. | nothing |
| `wowos-watchdog` | Every limit on starting and ending, and `--quit-after`. Started before anything that can wait. | nothing |
| `wowos-windows` | The window tracker: window events, the shell-hook window, the list of installed apps | other apps' windows |
| `wowos-status` | Wakes once a second. Volume, input language and battery every second, and the apps that have sound and the load of the processor and of the memory while the Control Hub shows them; network, radios, display brightness and what is playing every five seconds, which output is used and which radios there are every twenty, and all of these at once when the Control Hub opens | Windows services |
| `wowos-look` | Wakes once a second, and at once when a setting, the desk or a message from Windows (a new theme, wallpaper or display) asks for it: theme, the displays and what is on each, wallpaper glass (a new wallpaper's copies are made by `wowos-glass-copies`, and the glass that is up stays until they are ready), recycle bin (every 5 to 60 seconds, less often when the answer is slow), asking the wallpaper's worker for a picture when dark mode, the day (with a new picture every day), a display or the seed has moved, tidying up. The only thread that lays the surfaces out | disk, Windows' shell |
| `wowos-pointer` | Whether the pointer is over a solid part of the dock, whether a dock that hides itself is in view (and the two waits that the person set for it), when the dock goes to another display or another edge, when the previews of an app's windows go, and whether the pointer is pushed into a corner of the screen | nothing |
| `wowos-drop` | What is dragged onto the dock from other programs | the program the drag began in, Windows' handlers for folders, and the dock's page for at most half a second |
| `wowos-state` | Tells the pages of every change, one at a time and in the order the changes were made. Changes that pile up are joined | nothing |
| `wowos-save` | Writes the settings file | disk |
| `wowos-icons` | The queue of icon requests and the kept pictures | its helpers, for at most 4 seconds |

**In some modes only:**

| Thread | When | Owns |
|---|---|---|
| `wowos-desk` | Not in safe mode | Everything that changes the desktop: the taskbar, reserved screen space, the shortcuts. May wait on Explorer |
| `wowos-space` | Not in safe mode, while Quick Preview is switched on | The space bar in File Explorer's lists of files. Waits for nothing |
| `wowos-keys`, `wowos-keys-worker` | While the taskbar is hidden, for the Windows key; in both modes while the App Switcher is on | [The keyboard hook](#the-windows-key), and the thread that acts on what it noticed |
| `wowos-heartbeat` | Once the taskbar is taken | Every five seconds, whether the bar's window still answers |
| `wowos-drag-file`, `wowos-quick-file`, `wowos-stall-main`, `wowos-engine-test`, `wowos-report` | Only when a switch for testing asks for it (all but the last in development builds; see [CONTRIBUTING.md](../CONTRIBUTING.md#switches-for-testing)) | A drag from another program or the space bar played from a file; the main thread held for a while, to see that nothing waits for it; a failure of an engine process made up; what the program holds, printed three times (`--report`) |

**Made when needed, and gone when done:**

| Thread | Does |
|---|---|
| `wowos-find`, `wowos-files` | Finding files by name: one takes the newest request, the other talks to Windows' index |
| `wowos-icon-lookup` | Asks Windows for one icon. At most eight |
| `wowos-start`, `wowos-open` | One program being started, also with files that were dropped on it; one thing being opened. At most four and three |
| `wowos-raise` | Brings a window forward while something is held over its app |
| `wowos-newest`, `wowos-pictures` | What is in Downloads or in a folder kept in the dock: one reads the folder, at most four at a time and one for each folder; the others make the pictures of files, whether of such a folder or of the file that Search shows in its pane, at most three for one list and nine in all |
| `wowos-ask-folders`, `wowos-ask-place`, `wowos-keep-folders` | Folders dragged onto the dock: one for each drag looks whether all that is dragged are folders that can be kept; one asks whether the place of a kept folder on a server answers, at most four at a time; one keeps the folders that were let go between two icons |
| `wowos-raise-chooser` | Brings Windows' own window for choosing a folder or a settings file to the front, with the keyboard, as soon as it is there. Looks for it at most ten seconds |
| `wowos-quick`, `wowos-quick-read` | Quick Preview: one asks Explorer what is selected, reads what is to be seen of it, and makes the window the first time, at most three at a time; the others hand the web engine a file or a piece of one, at most eight at a time |
| `wowos-overview` | Moves the pictures in All Windows, one step for each time the screen is drawn. Lives as long as something moves |
| `wowos-switcher-watch`, `wowos-switcher-go` | The App Switcher: one watches each opening, has the sheet drawn when Alt is still held after 0.12 seconds, and gives the opening up if Alt came up unseen; the other brings the chosen app forward, at most three at a time |
| `wowos-fill`, `wowos-stay` | Puts files that were dropped on a folder there, for a program that does not wait for it; keeps the process until such files are there when WowOS is asked to quit meanwhile |
| `wowos-blocking` | The slow part of a command, so that it does not hold one of the workers that commands share: the look at a file for Search's pane (at most two at a time) and the file of what Search has learned. Also every window in which the person chooses (Add Folder…, Save Settings, Load Settings, Choose Folder…), for as long as the person takes |
| `wowos-apps` | Reads the list of installed apps again |
| `wowos-force-quit` | Asks the Force Quit question and ends what the person agreed to. Lives while the question is open |
| `wowos-overlay-make`, `wowos-settings-make`, `wowos-bar-make`, `wowos-previews-make`, `wowos-switcher-make` | Makes a web window, which the main thread cannot do for itself |
| `wowos-sleep`, `wowos-restart`, `wowos-shut-down`, `wowos-sign-out`, `wowos-theme`, `wowos-empty-bin`, `wowos-forget-used` | One action on the session each; the last deletes the file of what Search has learned once learning is switched off |
| `wowos-goodbye` | Waits a fifth of a second while a surface that has been closed fades, and then has its window hidden. One for each closing |
| `wowos-wallpaper` | The wallpaper's worker: one wish at a time, and every call into Explorer. Lives while there is a wish, and is given up after three minutes of silence ([The wallpaper](#the-wallpaper)) |
| `wowos-wallpaper-save`, `wowos-wallpaper-paint`, `wowos-wallpaper-show` | Writing a copy of a picture into Pictures, one at a time; drawing the small pictures of the Wallpaper page, one at a time, which never asks Windows; showing the copy that was saved in its folder |
| `wowos-glass-copies` | The copies of the wallpaper that glass is cut from, when a new wallpaper has to be decoded: one at a time, away from the look thread, which takes up what it made. The first glass of a run is made on the look thread |
| `wowos-recover` | Reloads a page after its engine process failed |
| `wowos-forget` | Deletes what the web engine wrote down about a failure: when WowOS starts, and ten seconds after each failure |
| `wowos-giveup`, `wowos-bounded`, `wowos-explain` | Ending when something is stuck: the sequence, one step with a limit, the message |

A picture that is written to a file, for the desktop or as a saved copy, is drawn by helper threads that the painter starts for
that one picture and ends with it: one fewer than the computer has processors, at most eight, at a low priority. They have no
names, since they only compute. The small pictures of the Wallpaper page are drawn on the thread that asks.

Two helpers in the code embody rule 3 and are the way to add a command that can wait:
`hand_over` and `blocking` in `commands.rs` move the wait off the shared workers, and `slots.rs`
bounds how many calls into Windows may hang at once. A call that has not come back after three
minutes is given up and no longer counts, so that a few programs that hang can never refuse
every later start.

## Repository layout

```
crates/wowos-shell/     Everything that talks to Windows. No interface code, no Tauri.
  examples/probe.rs     Prints what the core sees. Writes nothing but pictures, into a folder that it is given.
crates/wowos-guard/     The guard: a few lines around `wowos_shell::guard`, built as its own program.
                        Its build.rs writes in the name and version that File Explorer and Task Manager show.
crates/wowos-paint/     The painter: WowOS's own wallpapers, by arithmetic alone. No Windows, no files, no dependencies.
  examples/sheet.rs     Draws sheets of pictures to look at, and times the designs. Writes only into the folder it is given.
  tests/painter.rs      Holds every picture to numbers that are written down.
src-tauri/              The program: windows, commands and events, threads, the command line.
  installer/            What the setup program does besides copying files.
ui/                     The interface. One page serves every surface (?surface=<name>).
  src/lib/mock/         A stand-in core, so every surface runs in a plain browser.
  src/surfaces/stage/   A fake desktop that holds all the surfaces, for development.
docs/                   This document, the roadmap, the asset register, the installer, the changelog.
tools/                  Development scripts.
```

Core modules (`crates/wowos-shell/src`), by job:

| Job | Modules |
|---|---|
| The screen | `displays`, `geometry`, `layout` (where the bar, the dock and the room between them go, and Search's window), `dock_metrics` (the dock's sizes from its settings), `dock_hide` (when a dock that hides itself is in view, with its two waits), `dock_follow` (to another display or edge), `corners`, `place` |
| Our own windows | `surface`, `second_click` (keeps the second click of a double click from what is behind) |
| Other apps | `tracker`, `apps`, `catalog`, `icons`, `tiles` (their icons in one shape), `control`, `dock_model`, `thumbnail` (a window's live picture), `games` (whether a game has the display) |
| Files | `files` (found by name; the line to Windows' index and the rules for its rows are in `files/`), `newest` (what came into a folder last), `folders` (the folders kept in the dock, and the one call that has the person choose a folder or a settings file in Windows' own window), `places` (whether a path may be slow to answer), `drops` (dragged onto the dock), `open_with` (opened with a chosen app), `explorer` (what is selected in its windows), `space` (the space bar in them), `contents` (what is to be seen of a file), `pdf` (whether one asks for a password) |
| The system | `status`, `load` (how busy the processor and the memory are, read only while somebody looks), `sound` (outputs, and the volume of each app), `radios` (Wi-Fi and Bluetooth), `awake`, `appearance` (what Windows is set to), `actions`, `autostart`, `registry` |
| Glass | `wallpaper` (the desktop picture as Windows shows it, and the two copies of it that glass is cut from), `glass_steps` (what each strength is made of for each kind of surface, and the limit that keeps text readable), `glass_around` (the colour around each place, for something very bright behind dark glass), `imaging` |
| The wallpaper | `wallpaper_change` (what each display shows and whose it is, the record of what was there before, the calls that set, put back, save and show a picture or a slideshow, and a desktop that exists only in memory for tests) |
| Taking the taskbar's place | `taskbar`, `appbar`, `keys`, `switcher` (what the keys mean to the App Switcher, and where its choice stands), `guard` |
| Plumbing | `model` (the state sent to the interface), `settings` (the file, the table of settings and the rule for a web address), `journal` (what a reset, a style or a loaded settings file changed, and taking it back), `com`, `runloop`, `instance`, `util` |

Program modules (`src-tauri/src`):

| Job | Modules |
|---|---|
| Starting, ending, failing | `main`, `options`, `watchdog`, `engine`, `logging` |
| The one copy of the state, and saving it | `store`, `saver` |
| The background work | `shell` |
| The surfaces | `screens` (which display has what), `bars` (those of the other displays), `overlays` (Search, App Grid, All Windows, Settings), `overview` (what is in All Windows), `panels`, `newest` (the files of Downloads and of the kept folders), `previews` (of an app's windows), `quick` (Quick Preview), `switcher` (the App Switcher), `pointer`, `drops`, `glass`, `icons` |
| What a page may ask | `commands`, `finder` (files), `opener` (handing things to Windows), `slots`, `app_grid` (the apps for the App Grid and Settings: their arrangement, the hidden ones, the page that was left), `used` (what Search is used to open, kept only while learning is on), `peek` (a look at the file in Search's pane), `pictures` (the pictures of files, asked for by a word and never by a path), `settings_file` (the settings file and the folder of pictures that the person chooses) |
| How a surface goes | `goodbye` (it fades before its window is hidden) |
| The first start | `welcome` (whether the welcome comes, and when) |
| The desktop | `desk`, `trial` (the 20 seconds for which the taskbar is hidden before the person has said Keep) |
| The wallpaper | `wallpapers` (the worker that draws and sets the pictures and the slideshow of the person's folder, saving a copy, the small pictures of the Wallpaper page, and the errand of the uninstaller) |
| Tests on a computer in use | `dry` (development builds only) |

The painter (`crates/wowos-paint/src`):

| Job | Modules |
|---|---|
| What is asked, and the answer | `order` (which picture is wanted, how large, and the number that names it), `picture` (a picture drawn in any rows, in any order), `strips` (drawing on several threads and handing the strips over in order) |
| What a design is made of | `maths` (the few functions, written out so that every computer gives the same bytes), `noise`, `field` (what changes slowly, worked out on a coarse grid), `colour` (mixing in OKLab), `palettes` (the sets of colours, and which designs are offered) |
| The designs | `designs/`, one file for each: `haze`, `ridges`, `silk`, `paper`, `ribbons`, `night`, `shallows`, `sands` |

Six rules exist in both languages, because the core and the pages must come to the same answer:
dock sizes (`dock_metrics.rs`, `dock/metrics.ts`), the place of a panel (`place.rs`,
`panel-place.ts`), reordering the dock (`dock_model.rs`, `dock/reorder.ts`), the limit that keeps
text readable on glass (`glass_steps.rs` and `glass_around.rs`, `glass/limit.ts` and `glass/around.ts`), the size and place of Search's window
(`layout::search_box`, `search/box.ts`) and what may stand as a web address of one's own
(`settings::web_address_fits`, `search/engines.ts`, which the stand-in core also uses). Each pair is tested against
the same examples, so the two cannot drift apart. Five of them read one file of cases that both
languages' tests open (`dock_metrics_cases.json`, `dock_reorder_cases.json`, `glass_limit_cases.json` with `glass_around_cases.json`,
`search_box_cases.json`, `web_address_cases.json`, all in `crates/wowos-shell/src`); for the place of a panel the two
test files write out the same examples. Two tables are written once, as files that both languages
read: the table of settings (`settings_table.json`, see [Settings](#settings)) and the table of what each
strength of glass is made of (`glass_steps.json`, see [Glass](#glass)).

## Starting and ending

A program that takes the taskbar's place must not fail quietly. So one thread, the watchdog,
owns a limit for every step, waits for nothing, and is started before anything that can wait.

### Starting

1. Read the command line. An errand (`--restore-taskbar`, `--restore-wallpaper`, `--quit`) is done at once and the program ends.
2. Claim the session. If another copy runs, leave without a word: its bar is there to be seen. If it runs from
   another file, an older version in another folder most likely, ask first whether to quit that one and go on
   (`second_start` in `main.rs`), or whoever starts the new one takes the old one for it. The copy is known by the
   window of its desk thread, so one in safe mode, or one that has only just started, is not asked about. A start
   that touches nothing, or that a test has made, asks nobody. With Yes the entry for sign-in, if it names the other
   file, names this one from then on.
3. Start the watchdog.
4. If a record of a hidden taskbar exists, it was left by a copy that died: put the taskbar back.
5. Start the web engine and create the bar, the dock and the panel window, each with a listener
   for the engine's failures. Up to here the limit is 120 seconds, and for creating the windows 45.
6. Start the threads. The pages of the bar and the dock load, ask for the state, draw, and report
   in (`surface_loaded`). The limit is 45 seconds.
7. Take the first look: theme, display, wallpaper, layout. The bar and the dock appear.
8. Only now does the desk start. It will not hide the taskbar without the failure listener on both pages:
   a bar that went blank would leave a person with no taskbar, and nothing would know. The program then goes
   on beside the taskbar, and Settings says why.

A limit that is missed ends the program with a plain message and exit code 1. Nothing has been
taken from the desktop by then, and the message says so.

### Ending

A quit gives things back in the order that matters to the person: the desktop first (up to 8
seconds), then the settings file (up to 2), then the status thread (up to 2). A stuck Explorer, disk
or media player costs its share and no more. The wallpaper is not among what a quit gives back: the
picture that WowOS has put up, or the slideshow of the person's folder that it has started, stays,
as dark mode does. The wallpaper's worker is told to end, and given 0.3 seconds. The whole ending
has 15 seconds, after which the watchdog ends the process and the guard gives back whatever is still
owed.

A quit can also be asked for from outside, with `wowos.exe --quit`: that copy finds a window of the
running one's desk thread, checks that it runs from the same file, sends it a message, and waits for
the process to end. The setup program does this before it replaces or removes anything, so that WowOS
puts things back itself and an update does not depend on what Windows does after a forced end.

Files that were dropped on Downloads or on a folder kept in the dock are copied by Windows inside this
process. Ending would cut such a copy off, and a file that is cut off has its full size already, so
nobody would notice. If one is still
going on, everything else ends as described above, the session is free for another start, and the process
stays until the copy is finished (`shell::stay_for_files`). It does not stay when the desktop could not be
given back, because the guard then has to do that and waits for the process to end, nor when the person
signs out.

The last step is `TerminateProcess` on ourselves. The usual way out stops every other thread
first, the watchdog among them, and then runs the unload code of every library. A hang there
would leave a process nobody sees, holding the session's claim, and the next start would find a
copy "already running".

### When the web engine fails

Every web view has a listener for the engine's "process failed" event. What it does depends on
what ended:

| What ended | What happens |
|---|---|
| The process of a frame. Only Quick Preview has one, for a film, a sound, a drawing or a PDF | The preview closes. Nothing else is lost |
| The renderer, the graphics process, or a page that stopped answering | That surface's page is reloaded and asks for its state again. An open menu or overlay is closed first |
| The same surface for the fourth time in a minute | WowOS gives up |
| The engine's browser process | WowOS gives up at once: nothing in the engine works any more |
| A helper such as the audio or network service | It is written to the log. The engine starts it again by itself |

Giving up means: put the bar and the dock away, give the taskbar back, say in plain words what
happened and what became of the taskbar, and end with exit code 1. WowOS does not start itself
again, because the usual cause is a computer that has run out of memory.

Whatever ended, the engine writes down what it was doing at that moment, for Microsoft. Pieces of what was
shown can be in there, and in Quick Preview that is a person's own file. The engine leaves the sending to the
program if it is started with a setting that says so. Tauri has no way to pass that on, which is why WowOS
starts the engine itself. Then nothing is sent, and WowOS deletes what was written.

The listener cannot hear of a main thread that is stuck. Where that matters, which is whenever the
taskbar is hidden, the heartbeat asks Windows every five seconds whether the bar still answers, and gives up after about
half a minute of silence.

## Surfaces

| Surface | Window | Created | Takes the keyboard |
|---|---|---|---|
| Menu bar | Top edge of a display, full width; one for each display. It may be drawn as two rounded pieces; the window is still the whole strip, and a click in the gap between the pieces is the bar's | The main display's at start, the others' when there is a display for them | No |
| Dock | One edge of one display, below the menu bar, and deeper than the dock itself | At start | No |
| Panel (menus, Control Hub, Today) | One window, moved and resized for each use; larger than the panel by the room for its shadow | At start, hidden | Yes; closes when it loses the keyboard, and on a press beside the panel |
| Previews (the windows of an app) | Next to the app's icon in the dock, moved and resized for each use | At start, hidden; none while the setting is off | No |
| Search | Centred across the display: under the menu bar, high on the screen (usual) or in the middle; small, usual or large, and 300 CSS pixels wider with the look that has a pane beside the list | On first use | Yes; closes when it loses the keyboard |
| App Grid, All Windows | The whole display, inset by one pixel. The App Grid may draw itself as a sheet in the middle of it | On first use | Yes; close when they lose the keyboard |
| App Switcher | In the middle of the display that is in use, as large as its row of icons | When it is switched on, hidden; none while it is off | No; the app in front keeps it |
| Quick Preview | In the middle of the room between the bar and the dock, as large as what it shows | On first use | No; the list that the file is in keeps it |
| Settings | An ordinary window with a title bar, 880 by 620 to start with and 515 by 385 at least (less than 880 by 620 on a small display) | On first use | Yes |

**What the person chooses of a surface's shape** is read twice, by the core where it places the window and by the page where
it draws. Search's window comes from `layout::search_box`: the size (560, 680 or 820 CSS pixels wide, with a field and rows
that grow with it), the pane (300 more), the number of rows (6 to 12) and the place (just under the menu bar of that display,
or 19 or 36 per cent of the display's height from its top). A display too small for it cuts the window. The list shows whole
rows only, as many as fit above the end of the window and, for a dock along the bottom, 12 CSS pixels above the dock, and never
fewer than one (`rowsShown` in `search/box.ts`); the rest scrolls. The core sends the strip that the dock keeps with the message
that shows Search, as it does for the App Grid (`above_the_dock` in `overlays.rs`). The App Grid's window is always the whole
display. With `appGrid.frame` at `window` its page draws a sheet of at most 1080 by 760 CSS pixels in the middle of the room that
the dock leaves, with the glass of a panel, made dark unless the glass is solid; a press beside the sheet puts the grid away. The
sheet keeps 40 CSS pixels from the edges of that room, and as little as 8 on a display too low for one whole row; the icons are
made smaller, down to 40, where one row would not fit otherwise (`SHEET_LEAST_MARGIN` and `gridShape` in `grid/layout.ts`). The
dock stays in front of All Windows, and of the App Grid unless `appGrid.dock` is switched off.

**The keyboard.** The bar and the dock never take the keyboard: a click on them must not take it
from the app in use. So what they offer is to be a Search result as well, and most of it is: the Control
Hub and Today, mute and the media buttons, the dock's own items, and for each app in the dock Quit, Hide
and Keep in Dock. Some things only their menus have, and those need a mouse today: New Window, Show All
Windows of one app and Keep on Top; Force Quit and Hide Others, which Search leaves out on purpose, since they
act on windows that the person has not picked; moving an icon in the dock, by dragging or with Move Left and
Move Right in its menu (Move Up and Move Down in a dock at the side); and moving a folder that is kept in the
dock or taking it out, though Search opens it (see [Folders kept in the dock](#folders-kept-in-the-dock)).
[ROADMAP.md](ROADMAP.md) has what is planned for them.

**Assistive technology.** Each icon says its state in its name ("Mail, running, needs
attention"), since a dot or a colour cannot be heard. Search and the App Grid are a field with a
list, and say how many results there are once typing pauses; the pane beside Search's list is a
labelled region that is not read out as the chosen row changes. Menus, the Control Hub and Today
have roles and names, and the two tabs of the Control Hub are a tab list with one stop for Tab, in which the
arrow keys turn the page. A screen reader speaks every change of the name of what has the keyboard, so the
name of the readings button stays as it was when the button got the keyboard, while its figures go on changing
(`steadyName` in `lib/hub.ts`). The same words said twice are put in again after an empty moment (`SAY_AGAIN` in
`announce.ts`), or the second would not be heard. All Windows keeps its status line in the page at all times, empty when
there is nothing to say. Everything follows a Windows contrast theme and "show animations" being off. In a contrast theme a
button that has an edge of its own also has the ring of the keyboard (a test reads the styles of every surface that takes
the keyboard for this).

### Making a window a surface

Tauri creates each window transparent and without decorations. That is not enough: such a window
still appears in Alt+Tab and cannot be shorter than a title bar. `surface::adopt` then gives it
the styles of a shell surface: a plain pop-up, a tool window (so no taskbar button and no Alt+Tab
entry), always on top, never activated for the bar and dock, kept in place during desktop peek,
no system animation, border or rounding.

**After that, the window is shown, hidden, moved and stacked only through `wowos_shell::surface`.**
The windowing library rewrites all of a window's styles whenever it is asked to show, hide or
re-order one, which would undo the adoption. For the same reason a hidden surface is told to stop
rendering through the web view's own visibility, which acts on the engine's child window and
leaves the top-level window alone.

As a second line of defence each surface carries a small hook (`WM_STYLECHANGING`) that takes
frame and caption bits out of any later change to its styles. It keeps the title strip from
coming back. It does not make the library's own setters safe, because they also hide a window
they believe is not visible.

A web window must not be created from a synchronous command: those run on the main thread, which
the creation then waits on. Windows are created during start-up or from a spawned thread.

### Clicks pass through the empty part of the dock

The dock's window reaches much further into the display than the dock, to leave room for magnified
icons and their labels. The empty part must not swallow clicks meant for the window beneath, and web content
cannot be hit-tested per pixel. So the dock tells the core which rectangles are solid (at most
32), and `wowos-pointer` makes the whole window click-through except while the pointer is over one
of them. It looks at the pointer about 60 times a second while the pointer is near the dock, a button is down, the
previews of an app's windows are open or a wait of the dock or of a corner is running, and about 8 times a second
otherwise. This is the one place where the program polls faster than once a second.

While an icon is being dragged the page reports its whole window as solid, and that is how the
loop knows. If the button is let go outside the window, where the page may not hear it, the loop
tells the page (`dock://drag-released`), so an icon can never stay stuck to the pointer.

### The dock at the side

The dock stands at the bottom, or at the left or right side between the menu bar and the taskbar.

**There is one dock, not three.** The page works everything out along one axis: how far along the dock
something is, and how far up from its edge. Only `dock/side.ts` knows where that is in the window, so in
all other code of the dock "up" means away from the edge and "the bottom" is the edge, wherever it is.
Magnification, dragging, the shelf and its glass are the same code at each edge. What does differ: names
stand beside the icons, which takes a much deeper window (`LABEL_ZONE_BESIDE` in `dock_metrics`); menus
and previews open beside them; and the arrow keys go up and down.

**The setting says where the dock is to be, `dockEdge` in the state says where it is.** The two differ for
a moment after a change. The dock slides out of view at its old edge, its window is moved, and it slides in
at the new one (`dock_follow`, the rules that also take it to another display). The page draws itself for
the new edge while it is out of view, without the transitions it has otherwise, or the icons would be seen
flying there. A dock that hides itself stays in view for five seconds after such a move, so that the person
sees where it is now.

**The window's depth is a multiple of eight CSS pixels.** The web engine makes a page as large as the next whole CSS pixel. In
a window with a broken number of them the page is up to one pixel larger than the window, and a dock at the right or at the
bottom, which the page places from its far edge, would stand that much too near the edge of the display. A multiple of eight
is a whole number of physical pixels at every scale that is a whole number of eighths. A multiple of four is not at 187.5 %,
where four CSS pixels are 7.5.

**The shelf has three shapes** (`dock.shelf`), drawn by one component at every edge (`Shelf.svelte`, which the sample on the
page Dock uses as well). A *free* shelf floats at a gap from the edge (`dock.edgeGap`) with all four corners round. An *edge*
shelf reaches the edge of the display and rounds only its inner corners; it keeps no gap and no free strip beyond it, so
`dock_geometry` takes both as nothing and other windows are kept out of a strip as thick as the shelf alone. With *none* there
is no sheet, and each mark under an icon keeps one nearly whole ring of the opposite shade, so that it is seen over any picture
(`BARE_MARK_RING` in `dock/marks.ts`). The four looks on the page Dock (Shelf, Capsule, Ledge, Bare) are four ways to write
the shelf (the row "Dock panel": Floating, On the edge or None), the gap, the roundness, the spacing and the strength of glass
in one change. Of all this the core takes only the shelf, the gap, the size, the magnification and the
position, to size the window and to reserve room (`dock_geometry`); the roundness, the space between the icons and the reach
of the magnification are the page's own.

**A side is shorter than the bottom, so there may be more icons than fit,** and so may a display made low by large
text. They get smaller then, at every edge, until the whole dock fits with the icon at either end magnified
(`fittingSize` in `dock/metrics.ts`), down to 16 (`LEAST_FITTED`), which is less than the 24 that can be chosen. A
magnified dock is also kept inside the display with the pointer anywhere on it: where it would pass an end, the
magnification is made smaller (`fittingScale`), by as much as that needs and never below 1. The room kept free at
either end is the shelf's gap to the edge, but 6 pixels at most. A dock that has room is not touched. The room that other
windows keep free stays the one for the size that was chosen: they are not resized each time an app is opened or closed.

### Several displays

A display is described by an identifier that stays the same across restarts, its bounds, its work
area and its scale. Every position is worked out for one display, in physical pixels.

**One rule says which display has what** (`screens::arrangement`): the first so many have a menu bar,
and one has the dock. The look thread places the surfaces by it and the desk thread keeps room by it.
Each asks for itself when it gets to it, so neither waits for the other.

**The main display's bar is not like the others.** It is made at the start with the dock, it stays, and
everything that must work before the taskbar may be taken rests on it. The bars of other displays are
windows of their own (`bar-2`, `bar-3`, ...) that load the same page, with a number in the address
(`&seat=1`) by which it finds its own glass. They are made once the first look is done, shown when
their page has loaded, and destroyed when their display goes. Nothing waits for them.

**What is opened appears where it was asked for.** Menus, panels, Search, the App Grid, All Windows and
Settings open on the display of the bar, the dock or the corner they were opened from. With a key, Search
and All Windows take the display of the window in front, or of the pointer when the desktop is in front.
When the displays change, whatever is open closes.

**The scale is the core's to say.** The web engine would find the scale of a display by itself, but only
after the window has arrived there, when the page has already measured itself for the old one. So the
core places a window, tells the engine its scale (`engine::set_scale`) and only then asks the page to
draw. The number includes "Text size" from Windows' accessibility settings, by which the engine enlarges
every page, and the windows are sized with it, so that nothing is cut off. Settings, an ordinary window
that the person moves around, is left to the engine.

**The dock can be called.** If the person wants that, a pointer held for half a second against the same
edge of another display brings the dock there. The rules are in `dock_follow`, plain logic like those
for hiding: the dock slides out of view, is placed on the other display while it is out of view, and
slides in there. A button that is down, a held icon or an open menu of the dock keeps it where it is.
A display that is pulled out sends the dock back to the main one; when it returns, so does the dock.
Where two displays touch, nothing stops the pointer at the edge between them. A dock at that side is
called, or called back when it hides itself, by resting the pointer in the first few pixels.

`WOWOS_DISPLAYS_FILE` pretends that there are other displays than the computer has (see
[CONTRIBUTING.md](../CONTRIBUTING.md#switches-for-testing)). This is how all of this has been tried so
far. What only real ones can show is how Explorer keeps room on a display with a taskbar of its own, and
what Windows does to our windows when a display is pulled out.

### A dock that hides itself

The dock can be set to hide always, or only while the window in front lies over the place where
it rests. The same loop decides, with rules kept in `dock_hide` as plain logic with no Windows
calls so they can be tested: the dock leaves a moment after the pointer leaves it; it comes
back when the pointer is pushed against its edge, anywhere along it, and, if the person asked for that, has
rested there for a moment; and it stays while one of its menus, the previews of an app's windows, All Windows or
the App Grid (when that leaves the dock in view) is open or an icon is held. Beside the taskbar "the bottom" is
two places: the top of the taskbar, where the dock stands, and the last lines of the display, where a pointer
ends up that is pushed down, since nothing stops it at the taskbar. A dock at the side does not come for a
pointer beside the menu bar: people go to that corner all the time, for the first menu. The dock also comes
out by itself when it has to say that an app could not be opened, for as long as the words show. The decision
travels to the interface as `dockHidden` in the shell state.

**The two waits are the person's to set** (`Pace`, from `dock.hideDelay` and `dock.showDelay`). The dock stays 0.7 seconds
after the pointer has left it, unless the person makes that 0.1 to 5 seconds ("Wait before it slides away"). The pointer need
not rest against the edge at all, unless the person asks for up to 1.5 seconds ("Wait before it comes back"). A wait that has
begun is judged by the delay as it is at every look that follows, so that a change counts at once. The loop looks at the
pointer every frame for as long as a wait runs, since one may be a tenth of a second, and rests when none does. While the dock
never hides, both rows on the page Dock are dimmed and say so.

The window itself never moves or hides. The dock page slides its contents over the edge of its
own window and reports that no part of it is solid, so every click passes through. The slide
moves the dock's box and not a transform, because the shelf's glass is a picture pinned to the
window and a transform would drag the picture along with it.

While the pointer's position cannot be read, which is the case while the screen is locked or a
prompt for an administrator is up, the loop waits and changes nothing.

### Corners of the screen

A corner can be set to show all windows, those of the app in front or the desktop, to open the App Grid or
Search, or to lock the screen. None of them does anything until the person chooses so. The loop that
watches the pointer minds them too, with rules in `corners` that are plain logic like those above.

A corner has been asked for when the pointer was within two pixels of it for 0.12 seconds. It counts again
once the pointer has been 48 pixels away. What people do in a corner anyway must not set it off, so a visit
does not count:

- while a button is down, or when it was let go on the way there: a window that is thrown into the corner,
  or a click on something that is in it;
- while a menu is open or an icon of the dock is held;
- if the pointer was there already when WowOS started or the computer was unlocked;
- where the pointer can go on to another display. It passes there all the time;
- on a display that an app has to itself, such as a game or a film.

WowOS only watches. No window of ours lies in the corner, so a click there reaches what it always reached,
and Windows' own button for the desktop at the end of the taskbar works as before.

### Panels and overlays appear already drawn

A window shown before its page has drawn flashes empty. So opening is a short conversation:

1. The interface asks: `open_panel` for menus and panels, `open_item` or `run_action` for the App
   Grid, Search, All Windows and Settings.
2. The core places the still-hidden window, prepares its glass, and tells the page what to draw.
3. The page draws and reports back, with its size if it is a panel (`panel_ready`, `surface_ready`).
4. The core shows the window and gives it the keyboard; the page plays its entrance.

Closing hands the keyboard back to the window that had it. A menu, a panel, Search, the App Grid and Quick Preview then fade,
which takes about a tenth of a second (`goodbye.rs`). For the program they are closed from the first moment on: the record says
so, whoever opened them is told, and a click goes through the window to what lies beneath. The page hears `panel://leave`,
`surface://leave` or `quick://leave`, and 180 ms later the window is hidden, unless it has been asked for again by then. In
between the page only keeps what the core reports (`holdState`) and takes it in at the end, so that a surface goes as it was
left. The Control Hub's readings, which the core lets go of at once, do not turn to dashes in front of the person.

- **At once** go all of them when there are to be fewer animations, and an overlay when another overlay takes its place.
- **A panel that another panel replaces** keeps its window, and only the new one is drawn. One that Search, the App Grid
  or Settings replaces fades.
- **When something is started from Search or the App Grid,** nobody is handed the keyboard, because what comes up will take
  it. If nothing has when the window is hidden, it goes to the window beneath.

People press keys faster than windows open, so each overlay has one record of what is wanted.
A second press while Search is still coming up takes the opening back: the record changes first,
and after every step the core compares the window with the record and puts right what differs. No
lock is held while a window is shown or hidden. In the same spirit a panel that is asked for
before the panel's page listens is kept, and sent when the page reports in.

Lengths and positions that come from a page go through `layout::css_len` and are clamped to the
display before they become pixels.

A panel may change its size while it is open, as the Control Hub does when it turns to another page (the page about
sound, or the tab Today) or has something to say. Its page then reports its size once more. To grow, it asks for the
larger window first and fills it afterwards; to shrink, it gets smaller first. What the window has around the panel is
transparent, so the panel seems to grow by itself. How high a panel can be without covering what opened it, or leaving the
display, is the core's to say (`clear`, from `clear_height` in `panels.rs`, sent with the order to draw); what does not fit
scrolls in the Control Hub, in Today and in the newest files, and a long menu holds to the `room` that it is told.

**The Control Hub turns its page in place.** With the day as a tab (`hub.today`), the hub has two pages, Controls and Today,
and two buttons in the menu bar that open it: the symbol on Controls, the clock on Today. A press on the one whose page does
not show does not close the hub and open it again. If the hub is asked for while it is on the screen, and its side, place,
display and glass are the same, the page keeps the box, its glass and the hub in it, and only turns (`goesOn` in
`Panel.svelte`); on another display or with other glass it is drawn anew. A press on the button of the page that shows closes
the hub. A tab pressed inside the hub says so to the core (`panel_page`), which tells the window that opened the panel, and no
other, with `panel://page`, so that the bar lights the button of the page that shows. When the bar asks for the hub again,
the core ends what it had read for the page that went (the sound watch and the readings of the processor and the memory,
`closed` in `panels.rs`) and the hub asks anew for what the new page shows. If the page turned and the size did not
change, it still reports `panel_ready` once more, since the core places the window and gives it the keyboard by the
number of the panel.

**The menu bar stands in front of the panel that hangs under it.** A panel's window is larger than the panel by the room for
its shadow (28 CSS pixels on every side), and the panel hangs 5 CSS pixels below the bar. Left alone, the window would lie
over the bar on both sides of the panel and take the pointer there, where it draws nothing: a second press on the title or the symbol whose
panel is open would not close it, the pointer moved to the next title would not open that menu, and with the tab Today the
clock and the symbol of the hub could not be pressed while the page of the other showed. So the core puts the menu bar that
asked for the panel, on whichever display, in front of the panel's window (`bar_in_front` in `panels.rs`), and only when the
panel hangs below it: Settings, the dock and everything else are given none. `Panels::ready`, which every way of showing a
panel goes through, raises the bar and places the panel right behind it (`surface::place_behind`), so that a panel that is up
already never comes before the bar when its window changes its size, when a menu takes the place of another or when the hub
turns its page. A window that was hidden is shown and given the keyboard, which brings it in front of all, so the bar is
raised once more after that. A raise takes no focus (`SWP_NOACTIVATE`; the bar is `WS_EX_NOACTIVATE`), so the panel keeps the
keyboard; and if the bar's window is gone (its display was unplugged) the panel is placed as before. A press in the room for
the shadow lands on the panel's own window, which keeps the keyboard and so does not close the panel as a press elsewhere
does. The page therefore puts the panel away itself, as Search does with its own margin (`besidePanel` in `lib/panel.ts`: any
button, and it asks for the path of the event and not its target, so that something in the panel that is gone after its own
press does not count as beside it). That holds where the room lies over the dock or a page of Settings as well. This has been
tried on the stand-in with real mouse events, and by a script in the program on one display, also while the hub changes its
size. A real click in the panel, and a second display, have not been tried.

### Full-screen apps

When a window covers a whole display, the bar and the dock on that display hide, and come back when
it no longer does. What is on the other displays stays. The tracker decides this from rectangles: with
one display from that of the window in front, with several from that of the topmost window on each, so
that a film goes on undisturbed while the person works beside it. A window without a title counts when it fills a
display, since a game in full screen often sets none; the many other windows without a title are frames and helpers, and
are left out.

Opening Search, a menu or a panel over a full-screen app does not bring them back: WowOS's own
surfaces are not "the window in front". Settings is an ordinary window, so it does. Browsers make
their full-screen window one pixel lower while something else has the keyboard, so a window that was
covering the display still counts as covering it when one pixel is missing on a side.

**A game is left alone.** Search may be opened over a film or a browser that has the whole display. A game uses Alt+Space
itself, and a window that takes the keyboard can send it back to the taskbar, so [the shortcuts](#the-shortcuts) are let go of
for as long as a game has the display. A game is an app in front that fills its display and that Windows says is one
(`games.rs`): it reports a Direct3D full-screen program (`SHQueryUserNotificationState`), or Game Bar has recognised its program
file, which it notes as `MatchedExeFullPath` under `HKCU\System\GameConfigStore\Children`. The first is asked at every look, and
only while an app has the display. The notes are read once for each app.

### The Settings window

Settings is the one window of the program that is an ordinary one: the person can make it larger, maximise it
and zoom its page with the keys. It is made the first time it is asked for and thrown away when it is closed.
One page serves it (`ui/src/surfaces/settings`). The frame (`Settings.svelte`) draws what every page shares, and
each page (`pages/<Id>.svelte`) is made of parts (`parts/`). The pages, in the order of their tabs, are General, Appearance,
Wallpaper, Menu Bar, Dock, Search, App Grid, Control Hub, Screen Corners, Keyboard Shortcuts and About (`lib/settings/pages.ts`). The
window's own [README](../ui/src/surfaces/settings/README.md) says how to make a page.

**Every setting has a place** (`lib/settings/places/<id>.ts`): the key of its title, its note, the other words that
it is found by, and a name for each of its words. The rows of a page, the field that finds a row and the button that
resets a page are all made from places, so none of them can leave a setting out. A setting of the table
(see [Settings](#settings)) that has no place fails a test, unless it is on the short list of those that have no row on
purpose, each with its reason: the apps in the dock, which are kept by dragging them there; the switch that says whether open
apps are marked, which the row Mark open apps writes (None turns it off and leaves the way of marking as it was; the other
three words turn it on and write the way); and the seed of the wallpaper, which Another One writes.

**A row that cannot be used says why.** A row that is there but cannot be used while another setting is as it is (the delays
of a dock that never hides, the percentage of the battery while the battery is not among the symbols, the darkness of an App
Grid that has a plain background, the roundness of a dock with no panel) has an `off` in its
place: a function of the state that gives the words that say why. The row stays, so that Find never leads to nothing; it is
drawn dimmed, its control is switched off by a disabled `fieldset` round it, and the words replace its note. Each reason names
what to choose or switch on to use the row (a test asks for it, but for On several displays with a folder, where Windows
does it all by itself), and in a contrast theme it is drawn in `GrayText` at full strength.

**A row that is only for one state is not there in the others** (`when` in its place; the page asks the same function,
`here`, as Find does): the two sliders of Magnification while it is not Custom, Another One and Previous One while WowOS does
not draw the wallpaper, and the three rows of the slideshow while a folder is not the wallpaper. Find does not offer such a
row, but the row that decides it carries its words in its own `also`, so a search for "shuffle" or "reach" ends at the row
where it can be brought back; a link to the absent row goes there as well (`needs` in its place).

**Long lists, and a field for text.** A row of segments suits a few words, and not a list of seven search engines or of whole
numbers. `Select` (`parts/Select.svelte`) is the engine's own list, with its arrow keys and type-ahead, named for a screen
reader by the title of its row; if the core refuses what was chosen, it puts the old value back. It serves the search engine
for web results, the columns and rows of the App Grid, how often the slideshow of a folder goes on, and where each of WowOS's
own icons stands in the dock. A whole number that can also mean "as many as fit" (`zero` in the table: 0) has "Automatic"
as the first of its items. `TextField` is for the one setting
that is a text, the web address of the person's own search engine (`search.webAddress`). It writes when the person leaves the
field or presses Enter; if the core refuses the address, the field keeps what was typed, is marked as wrong, and the problem
line says why. The sliders (`Slide`) say what the thumb is at while it is held and when it is let go (`onmove`), which the
pictures on the pages Dock and Wallpaper use to follow it.

**Find a setting.** A field above the tabs; `Ctrl+F` reaches it from anywhere in the window, the arrow keys and
`Enter` work as in Search, and `Escape` empties the field and, once it is empty, closes the window. (While the
question of [the trial](#the-trial) is on the screen, `Escape` is Put It Back.) `findPlaces`
ranks the rows by title, other words, note and page. A word is let off by one letter only when no row has it as it
was typed, so that "clock" does not find Minimize on Click. When nothing answers a whole sentence, one word that nothing
knows is let go of, and failing that, in a sentence of three words or more, the rows that have half of its words are offered.
A row that is not there now is not offered, so a result never leads to a row that is not shown. The index (`lib/settings/find`)
is a good part of what the window loads and nothing needs it before the field is used, so the frame fetches it when the
field first gets the keyboard (`learnFinder` in `Settings.svelte`). Until it has come no list is drawn, so that "Nothing
matches that" is not said before anything was looked for.

**Opening at a row.** Three ways come to the same path: the action `settings:<page or setting>` (the dock's menu
opens Settings at its own page this way), the event `settings://section` while the window is open, and
`?section=` in the address of a window that is made for it. The core lets through only letters, digits and dots, 64
of them at most (`open_settings`). The window opens the page, brings the row to the middle, lights it for two
seconds (a still mark when animations are fewer) and puts the keyboard on its control. A row that is not there now
lights the row that decides it (`needs` in its place: the largest size of the dock, while Magnification is Off, Subtle or
Large, leads to the row Magnification; the rows of the slideshow lead to Choose Folder…, and Another One to the designs),
and else the heading of the page. A word that names only a page opens the page, and one that
names nothing opens General.

**Reset This Page, and Undo.** Every page that has settings of ours ends in Reset This Page, drawn by the frame
(`parts/Foot.svelte`) from the places of the page, so that no page can forget it; General and About have none.
It sends, in one `reset_settings`, the settings of the table that have a place on the page and that a reset puts
back, with the two that have no row and still belong to a page (the seed of the wallpaper, and the switch for marking open
apps; `ALSO` in `lib/settings/reset.ts`), and is off while they are all as they come. On the page Dock, Custom
magnification that was chosen by hand is part of the page too: the button stays on while it is asked for, and Reset ends it.
Under every page a line then says which page was reset and offers
Undo, for as long as `get_info` says that there is something to take back. A style that was applied and a settings
file that was loaded leave the same journal, and the line says that instead (`get_info().undo.what` is `reset`, `style` or
`file`). That is also so after the window was closed and opened again, and after WowOS was started again, because the core keeps
what the reset changed in the settings file (see [Settings](#settings)).

**The page General** has, beside starting at sign-in and hiding the taskbar, Save Settings and Load Settings. Each has the
core open Windows' own window for choosing the file (`folders::choose`, the one function that asks the person to choose
anything, called only by `settings_file::ask`), and the page is told what came of it and never a path. A file holds every
setting that may travel; not the apps in the dock, what starts at sign-in, hiding the taskbar, the address of the person's own
search engine, what Search has learned or anything of the wallpaper, which is this computer's (`carry: false` in the table).
A file that is read is taken name by name through the same refusals as one change, so that what does not fit is left out and
the rest comes, and nothing is taken that the table does not name. The line under the buttons says that the settings were
saved or loaded, and, when values of the file were left out, that some choices were left out because they stay on this
computer; it gives no counts, and a file of which nothing came says only that (`sayOf` in `lib/settings/file.ts`). One Undo
takes a loaded file back. A file that is not WowOS's, one that a
newer WowOS saved and one that is too large (4 MB) are refused, each with its own sentence.

**The page Appearance** begins with six styles: As It Comes, Clear Day, Ink, Paper, Quiet and Large, each a card with a small
picture of a desktop in that style (`art/Mini.svelte`, which follows the style's bar, shelf, size, spacing, roundness,
strengths and accent). Each is painted on the scene that its style is made for, whether or not the tick below is set: a day for
Clear Day and Paper, a night for Ink, the page's own for the others (`styleMini` in `lib/settings/mini-of.ts`). A style moves
many settings, so on these six cards the arrow keys only move the focus, and Space or Enter chooses (`focusOnly` of `Cards`).
A style is one fixed list of 21 settings, the glass, the accent, the text colour, the menu bar, the Control Hub and the dock
(`lib/settings/styles.ts`), and names only what differs from the usual values of the table, so that one click leaves nothing
of the style before it. Quiet, for one, is thin glass, a graphite accent, the Control Hub as a list, and a dock with icons of
44, no panel and no magnification that hides while a window covers it. It is written in one `change_settings` with
`undo: 'style'`; the journal keeps the first earlier value across a run of styles, so the one Undo beside the cards
("Take the style back") goes back to what there was before the first. On the other pages the line under the page offers the
same Undo. A style never changes the position of the dock or its apps, the keys, the web address or what starts with
Windows. The tick "Also change the wallpaper" is no setting, only the state of the window, and starts off, so that a style
never puts a picture on the desktop unasked; with it on, a style also sets the five wallpaper settings that it has (all but
Large, which has no picture), and a design that the core does not offer is replaced by the first one that it does. Below
the styles are the choices that they are made of: the kind of glass, its strength, the accent colour, the colour of the text
on glass and whether animations are fewer (see [Glass](#glass)); under From Windows the page shows what Windows says about
light and dark, its accent, transparency and animation. The styles, the kinds of glass, its strengths and the colours of the
text are cards, each with a small still picture of a desktop; the accent is a row of dots. The picture is made from the real
table of tints, the real limit and the real tokens of the glass, but it is a drawing of the glass and not the glass: it has
no lens, only the picture a little larger along the rim, and light on it. The filters for that are defined once for the page
(`art/MiniFilters.svelte`), and each picture refers to them. While Windows has
transparency off, all glass is solid, and the cards for the strength are disabled. The page says why, and offers the page
of Windows where it is turned on.

**The pages Menu Bar and Dock** show what they set. The menu bar has two cards for its shape, Full width or Two rounded
pieces, each a small drawing of the bar in that look from what is set (`art/BarPicture.svelte`: its height, the menus, the
symbols and their order, the spacing, the date beside or under the time); it is a diagram of the bar and not a picture of it.
The forms of the date are written as today's date in the order and language of the person's region, and the six marks for the
logo as themselves. The page Dock begins with four cards, Shelf, Capsule, Ledge and Bare, each a sample of one look. A card
writes five settings in one change and has no Undo of its own; a slider moved afterwards makes the dock a look of the person's
own. After the cards come Position (and Show the dock on, with more than one display), Icon size, Magnification and Hide the
dock with its two waits, and then the whole dock in small (`art/DockSample.svelte`), directly above the rows that shape the
shelf: Dock panel, Distance from the edge, Roundness and Space between icons. It is drawn with the dock's own geometry,
layout, shelf and marks (`dockGeometry`, `layoutDock`, `Shelf.svelte`, `Mark.svelte`), so a look is the same in both, and it
follows a slider while the thumb is held, before the value is written. The picture behind its shelf is dark or light as the
core judged the picture under the real dock, while the text colour is Automatic; with a colour of the person's own that
judgement does not apply, and it follows the design that WowOS draws, or else the theme of Windows. It stands in the page
like any other row and does not follow it down, because a box that stays in view would hide the control that has the
keyboard: no box of the window stays in view while a page scrolls, and the main display in small that begins the pages Search
and App Grid is no exception (a test reads every style for it).

**Magnification and the marks.** Magnification is one row of four words: Off, Subtle, Large and Custom
(`lib/settings/magnify.svelte.ts`). Subtle and Large are each a largest size with a reach (1.3 times and 2; 1.7 times and 2.6,
which is what the dock comes as); Off keeps the numbers for the next time, and numbers that are neither pair read as Custom.
The two sliders, Largest size and How far magnification reaches, are on the page only while it is Custom, and Custom stays
once it was chosen in the window, so that a slider does not vanish under the thumb when it passes a pair. Mark open apps is
one row of four words, None, Dot, Dash and A dot for each window (`lib/settings/mark.ts`), and Color of the mark below it is
dimmed while it is None. Under a caption for WowOS's own icons stand five lists (Files, App Grid, Today tile, Downloads and
Recycle Bin), each Before the apps, After the apps or Off.

**The page App Grid** (`pages/Grid.svelte`, between Search and Control Hub; its places are `lib/settings/places/grid.ts`) has
the choices for the App Grid. On top is the grid in small on the main display, drawn from the sums that the grid itself uses
(`planOf` and `cellAt`, put together in `lib/grid/picture.ts`), with a line under it that says how many icons a page holds
(columns across, rows down), which a screen reader is told when it changes. Two cards say how the grid opens: as the whole
screen or as a window in the middle. Then come the size of the icons (Small, Usual, Large, Largest), Columns and Rows (lists
that begin with Automatic, then 4 to 10 and 2 to 7), whether names stand under the icons, what is behind them (Your wallpaper
or A plain color), how dark that is (Lighter, Usual or Darker; dimmed, with its reason, on a plain background, which has
nothing to darken), whether the dock stays in view, and whether the grid opens at the first page or at the page that was left.
The last row lists the apps that were hidden from the grid, each with Show Again. When one comes back, the keyboard goes on to
the next button and a status line names the app. The list is no setting of the table (the core keeps it, `grid_hide`), so Reset
This Page leaves the apps hidden, which the row's note says.

**The page Control Hub** (`pages/Hub.svelte`; its places are `lib/settings/places/hub.ts`) chooses the four settings of the
hub (see [The Control Hub](#the-control-hub)). The look is a row of cards, one for each word of `hub.look`, each a small
drawing of the hub in that look (`lib/hub-picture.ts` works the shapes out from the same `blocksOf` and `quickOf` as the real
hub, and `art/HubPicture.svelte` draws them). They are drawn for a made-up laptop that has a battery, a brightness to set,
both radios and music, so that every part that is switched on shows whatever this computer lacks, all at one scale, and they
follow the two lists below, the setting Calendar, the scheme, the accent and the kind of glass chosen on the page Appearance.
The parts, and the quick switches under them, are lists to switch on and off and to put in order (`parts/Arrange.svelte`; the
rules are in `lib/shown-list.ts`, and the line is moved by pulling its grip or, from the keyboard, with the arrow keys). A
line that is switched off goes below the others, but only when the pointer or the keyboard has left the list, so that a second
click does not hit the line that would have moved up. A part that this computer lacks says so and can still be switched on.
While the part Quick switches is off, the list of quick switches is disabled and its note says why. The row Calendar
(`hub.today`) says what a click on the time in the menu bar opens: Today as a panel of its own, which is the usual, or Today
as a tab in the Control Hub; with the tab, the drawings show the tabs (`withTabs` in `lib/hub-picture.ts`). The date tile in
the dock opens Today as a panel of its own either way. The last row is a button that opens the real hub under it, since the
cards only draw it. The drawings are held by `lib/hub-picture.test.ts`, and the page by `pages/hub.test.ts` in the same folder
as the page.

**The page Wallpaper** (`pages/Wallpaper.svelte`, with `lib/wallpaper.ts` and `lib/wallpaper.svelte.ts`) is the designs of the
painter as cards: the ones that the core offers (before it has answered, every design of the table) and, when there are two
or more, Any, which leaves the design to the number of the picture, so that every new picture is another design. Each card is
the design as the core draws it, large and at once, in the set of colours, the turn of the colours and the light or dark that
are chosen, and a click on one puts it on the desktop. The first row says what is on the desktop now, with a small picture of
what each display shows while it shows WowOS's. Then come the sets of colours (a disc of colours for each, from the core's own
list, so that the page offers for a design only the sets that the painter has for it), light or dark (with dark mode, always
light, or always dark) and Turn the colors, a slider from -180 to 180 degrees round the colour wheel. The picture on the
desktop is drawn again when the thumb is let go; the cards follow it on the way, a few pictures a second. Under Your own
pictures, Choose Folder… has the person choose a folder in Windows' own window, and Windows then shows its pictures one
after the other. WowOS sets the slideshow up with the pictures that are in the folder, whether to shuffle them and how long
each stays (New picture every: 30 minutes, 1 hour or 1 day; Shuffle; Fit to the screen: Fill the screen or Fit inside), and
never copies or changes a picture. These three rows follow the button, and only while a folder is the wallpaper. The page is
told the name of the folder and never its place. Next, Change it by itself is Never or Every day, which is a new picture each
day, made from the number that was chosen and the date. It can be set at any time, and its note says that it starts once a
design is chosen. On several displays is the same picture on all of them or one of its own on each, drawn for its size, and
is there only with more than one display. Another One writes a new number. Previous One goes back through the last eight
pictures, by writing the design, the set, the turn and the number again, and is off while a new picture comes every day or
while there is no earlier one. Both are on the page only while WowOS draws the wallpaper. Last come Save a Copy (the design
and the colours that are chosen, which the row names, whatever is on the desktop; a size from this display's up to 8K, with
progress, Stop and Show in Folder) and Put Back the One from Before.

The rows of the slideshow, Another One and Previous One are on the page only while the source is the one they are for (`when`
in their places), since five dimmed rows would give one reason. The row that decides them carries their words: the designs for
the first two, Choose Folder… for the others. Find leads there, and so does a link to one of them (`needs`). On several
displays is dimmed while a folder is the wallpaper, and says that Windows shows it on every display by itself. Put Back always
says why it cannot be used, so that Find never leads to nothing. A click has to feel answered at once although drawing and
Windows take a second, so the page (`WallpaperPage`) keeps its own account of what it has asked for: the ring moves to the
card at once and the first row says that a picture is being drawn, because the core says `drawing` only to a page that asks,
or when a job ends. What the core tells the page is under [The wallpaper](#the-wallpaper). Reset This Page here changes
`wallpaper.source` back to `windows`, so it puts the old picture back too, and the page says so beside its button. The
stand-in core answers in the order that the real worker does (`lib/mock/wallpaper.ts`). The tests are
`pages/wallpaper.test.ts` beside the page, `lib/wallpaper.test.ts`, `lib/wallpaper.svelte.test.ts`,
`lib/mock/wallpaper.test.ts` and `lib/mock/core.wallpaper.test.ts`.
## Other apps and their windows

- **Tracking.** One pass over all windows at start, then window events from Windows and the shell
  hook for windows asking for attention. Events only say that something changed; the tracker then
  looks at the window itself, and a slow rescan every four seconds corrects anything an event
  missed. A change is reported 40 ms after it, together with whatever else changes meanwhile, and
  a window that changes without a pause (a terminal renaming itself) at most every 100 ms.
  Nothing is injected into other programs.
- **The app in front** is asked for with every report as well as taken from the events. Windows says
  once that a window came to the front, and for an app that is just starting this is often before
  its window has a title or can be seen, so before it counts as a window.
- **Which windows count.** The same rules the taskbar uses: visible, not cloaked, not a tool
  window, not owned by another window, and so on. A window on another virtual desktop is cloaked too, and
  still counts. A window without a title counts only when it fills a whole
  display, as a game or a video player in full screen often does, and is listed under the name of its app. Were
  it left out, the menu bar and the dock would stay over the game. The many untitled frames and helpers that
  programs keep are left out.
- **Identity.** An app is known by the identifier it registers with Windows when it has one,
  otherwise by the path of its program. The list of installed apps then settles ambiguous cases:
  a window whose own identifier is not a listed app joins the listed app that owns its program.
  That is what makes a pinned app and the same app running one icon, not two. Two kinds of
  shortcut never lend their name to a program (`catalog::aliases`): one that points at File
  Explorer or another process of Windows itself, and one that gives something to a program which
  only opens or runs what it is given, such as a command prompt. Many computers come with an
  advertisement that is File Explorer with a web address; without this rule every folder window
  went by its name.
- **Installed apps** come from the folder Windows itself uses for its app list, minus
  uninstallers, manuals and web links, also those written as File Explorer with an address.
  Windows' own administrative tools are marked, so Search finds them and the App Grid leaves
  them out.

Apps running as administrator cannot be controlled, or fully observed, from an ordinary program.
They are shown and marked.

### Acting on a window

Minimising and closing are requests posted to the other app. Bringing a window forward, moving
it, keeping it on top and typing into it reach into the other app's thread. They run on a worker,
never on the interface's thread, and are not attempted on a window Windows has already marked as
not responding, except for the first plain request to bring it forward. Bringing a window forward
follows Windows' rules for who may do so, with fallbacks, and checks the result.

A window can also be put in front without getting the keyboard, for files that are being dragged to it.
Windows allows a program in the background only to have a window stay above all others. So it is made
that for a moment and then an ordinary one again, together with its dialogs.

A page may name only a window the tracker lists at that moment, and only an app the shell knows:
running, pinned or installed. It may send only the key shortcuts its menus show
(`control::MENU_CHORDS`) and the function keys, alone or with Ctrl or Shift, and never one with Alt
or the Windows key.

### What stands in the dock

The core lists what the dock could show, in an order that never changes: Files, the App Grid, the pinned
apps, the other running apps, a separator, the folders that are kept, Downloads and the Recycle Bin
(`dock_model::dock`). The page turns that list into what is drawn (`shownItems` in `ui/src/lib/dock/items.ts`).
WowOS's own items, Files, App Grid, Downloads, Recycle Bin and the Today tile, each have a setting
(`dock.items.files`, `grid`, `downloads`, `bin` and `today`) with three answers: before the apps, after them,
or off. Files and App Grid are before the apps at first, Downloads and the Recycle Bin after them, and the
tile is off. "Remove from Dock" in the menu of such an icon writes "off" for it, and Settings, under Dock, puts
it back or moves it to the other side of the apps. Only the page does this. The core's list is not cut down, so
Search still finds Files, Downloads and the Recycle Bin by name. Before the apps the own items stand in the order
Files, App Grid, Today tile, Downloads, Recycle Bin. After the apps come the separator, which is there only when
something follows it, then the own items that are put there (Files, App Grid, Today tile), then the folders that are
kept, then Downloads and the Recycle Bin. While Files is off, a File Explorer that is open is one more running app,
which cannot be pinned or dragged.

**The date tile** is the page's own. The core never lists it, and nothing that is dragged onto it is taken
(the page names no item for it). It shows the weekday and the day of the month, in the Gregorian calendar and
Latin digits in every region, as the calendar behind it does, so that the two cannot name different days. It is
drawn again when the day changes, which the page looks for once a minute, as the bar does for the clock. A screen
reader is told the whole date, and that the tile opens a panel. A click opens the Today panel at the tile. That
panel is the one the clock in the menu bar opens, unless the person has Today as a tab of the Control Hub: from
the tile it is always the panel and never the tab ([The Control Hub](#the-control-hub)).

**The marks** are under running apps only. `dock.showRunningDots` switches them on or off. `dock.mark` makes
each a dot, a dash, or one dot for each window of the app, up to three, and `dock.markColor` makes it light or
dark to suit the glass, or the accent colour. Each has a ring of the opposite shade, so that it can be seen on
any glass. Where the dock has no shelf the picture is the only ground, and it may change from light to dark
under one mark. There the mark is whole, its ring is wider and nearly whole (`BARE_MARK_RING` in
`dock/marks.ts`), and the marks of an app stand further apart. A test (`marks.contrast.test.ts`) holds a mark in
the accent colour to 3 to 1 against its ring over the glass of a shelf at every strength. With no shelf it holds
a mark to 5 to 1 against its ring on every grey and every strong colour, and the accent colour to 3 to 1.

### What a click on the dock does

A click on an app that is not running starts it. On one that is running it brings the window forward
that was used last, one that is on the screen before one that is minimised. On the app already in front
it steps to the app's next window, or minimises the only one if the setting says so
(`dock.minimizeOnClick`). Only the dock's icons do the last two. Search, the App Grid and the menus always
bring an app forward, because someone who asks for an app by name never wants it to disappear.

**An app with several windows** can be asked to do something else (`dock.severalWindows`). The usual answer is
the one above: go to the next window. The other, "choose from all windows", has a click on an app with two
or more windows show All Windows with only that app's windows (`show_windows`), whether the app is in front or
not. With one window, or none, a click does as it always does.

**The middle button** (`dock.middleClick`) does nothing at first. It can open a new window of the app (an app
that is not running is started), or ask the app's windows to close. That is `quit_app` without force, so an
app can still ask about what has not been saved, and it is not done for an app that is not running or that runs
as administrator. It acts only on an app's icon, only when the button is let go over the icon it went down on,
and not while an icon is held or a menu is open.

Many people double-click icons out of habit. So the second click of a double click counts only if
the app was in front at the first: otherwise it would undo what the first one did. With the choice of all
windows, the clicks after the first on an app with several windows never count, since the first has opened the
view and the second would close it again.

In a menu, the App Grid, Search, the previews, All Windows and the newest files one click is enough as well,
and the window it was in goes away at once. The second click would reach whatever is behind: it would bring
that in front of what was just opened, or press something in it. So for as long as Windows waits for a
second click, a small window that nobody sees stands under the pointer. It takes that click and goes
(`second_click.rs`).

**While something of an icon is open,** its menu or the newest files, a click on that icon only closes it. On
another icon a click does what it always does, and the right button changes to that icon's menu. The dock
and the bar never take the keyboard, so Windows does not tell an open menu that the person has clicked on
one of them. Their pages close it themselves, also when the click is on the empty part of either.

### Previews of an app's windows

When the pointer has rested on the icon of a running app for 0.4 seconds, the app's windows appear above
it, each with its title and a live picture. A click on one goes to that window, and the button in its
corner closes it.

**Windows draws the pictures.** It puts the screen together from a picture of every window, and draws one
a second time, smaller and into a window of ours, when asked (`thumbnail.rs`). Such a picture is as live as
the window, costs next to nothing, and never comes into WowOS's hands: the program says where to draw and
cannot read what is drawn. Two things follow from it. The picture lies over the page, so the title and the
button are above it and not on it. And a minimised window shows what it looked like last, which is why its
picture is drawn faintly.

**It is the conversation of a panel, with one more answer.** The dock's page says on which icon the pointer
rests and where that icon is (`show_previews`). The core tells the previews' page the windows, how large
each is, and how much room there is (`previews://show`). The page lays them out, leaves a place free for
each picture, and answers where those are (`previews_ready`). Then the core puts the window in its place
and has Windows draw. When the app's windows change meanwhile, the core asks again under a new number, so
that a late answer is not taken for the new one. At most 24 windows are shown, and the page says how many
there are besides.

**When they go** is decided by the loop that watches the pointer, since a page hears nothing of a pointer
that is not over it. They stay while the pointer is on them, on the icon, or on its way from one to the
other. That way may lead across other icons, so they wait for as long as the pointer keeps getting nearer.
Otherwise they go after 0.3 seconds, or 0.2 while the pointer is on another part of the dock. There the
page asks for the windows of the next app sooner than that, so one app's previews take the place of the
other's. They do so without a fade, as a menu does that follows another along the menu bar. They also go
when something is opened or an icon is held.

The previews never take the keyboard. Those who use only the keyboard have All Windows, and find the open
windows in Search.

### Folders kept in the dock

After the separator, in front of Downloads and the Recycle Bin, the dock can hold folders of the person's own,
20 at most (`folders::MOST`). `dock_model::dock` puts them there in the order they are kept in, and the pages see
each as an item of the kind `folder`. The person can move them among themselves, as the pinned apps. (The App
Grid has folders too, which are groups of apps and have nothing to do with these.)

**A folder is kept by its path and by the name that Windows shows for it** (`KeptFolder`, `folders.rs`), which for
a drive and for some other folders is not the last part of the path. The name loses its control characters and
is cut at 100 characters; if Windows gives none, the last part of the path is used. A shortcut to a folder that
is dragged in is kept as the folder it leads to.

**The pages are told the name and an id, never the path.** The id is `folder:` and sixteen hexadecimal digits made
from the path in lower case (`folders::id_of`), so the same folder has the same id in every run, however the
letters of its path are written. It is also the key of the folder's icon. The core finds a folder by its id
(`Shared::folder`), so a page can only name a folder that is kept. No command takes a path to keep.
`add_dock_folder` takes nothing and has the person choose in Windows' own window for that, in the language of
Windows (`folders::choose` with `Ask::Folder`, called by `settings_file::ask`, which asks for settings files in
the same way; it gives only folders that have a path). A drag brings the paths from the program it began in.

**Every change goes through `Shared::change_folders`,** which is a change of the settings like any other: it
decides from the list as it is when the lock is taken, tidies it, tells the pages, has it written and builds the
dock again. `keep_folders`, `move_dock_folder` and `remove_dock_folder` in `commands.rs` are its callers. Before
a folder is kept it must pass what `finder::check_path` asks of a path, and it must not be Downloads, which has a
place of its own. One that is kept again goes to its new place. Taking a folder out takes it out of the list and
does nothing to the folder. `folders::tidy` runs when settings are read and when they change: it drops a path that
is not a full one, has a control character or is longer than 1,024 bytes, a folder that is there twice, however its
letters are written, and whatever is beyond 20.

**The list has a place of its own in the settings file,** beside `settings`, `grid`, `gridHidden` and `undo`, and is
not among the settings that the pages are told ([Data on disk](#data-on-disk)). No setting is named after it, so
`set_setting` cannot reach it. A settings file that the person saves from Settings leaves it out: only settings
travel in it.

**Where a folder lands** is worked out by the page, which knows where the icons are: `planDrop` for one that is
dragged along the dock, which can also say that it is to be taken out, and `folderPlace` for one that comes from
another program. Each names the kept folder that it goes in front of, or none for the end. The core puts it there
(`folders::moved` and `folders::with`). These rules are not in the table of cases that the pinned apps' rules are
held to.

**Dragging one in** is a part of [Dropping files on the dock](#dropping-files-on-the-dock). A thread of its own
(`wowos-ask-folders`) looks whether everything that is dragged is a folder that the dock can keep: shortcuts are
followed first, a whole drive counts, and a thing that is not a folder, or more than 20 things, ends it. Only
then is the page told (`folders` in `dock://files`), and only then may it answer with a place between two kept
folders in place of an icon.

**A click** shows the newest files (below), or opens the folder when that is switched off (`open_item`). Opening
looks at the path once more first: where a file has taken the place of the folder, it is not handed over, because
that would run it. A folder that has gone from the disk cannot be read for the list either, so the click comes to
the same opening. It finds the folder gone, and the dock says that it could not be opened. The folder keeps its
place, in case it comes back. Search finds a kept folder by its name among the dock's own places, and opens it
the same way, without the panel.

**The icon** is the picture that Windows has of the folder, asked for by the path that the core has in its list of
what it has met (see [Icons](#icons)). A screen reader says "Projects, folder".

Tried so far, in the real program: folders and files made for the test; drags played from a file in place of a
pointer; a scripted pointer; a script that worked Windows' own window for choosing a folder; a folder that had gone
from the disk; a shortcut to a folder, a whole drive, a ZIP file (which is no folder) and names with odd
characters. Not tried: a real drag from File Explorer, and use by hand.

### The newest files of a folder in the dock

A click on Downloads, or on a folder that is kept in the dock, shows what came into it last, in a panel at the
icon: up to 15 files in rows of five, fewer on a small display, and the folder itself one button away. The
panel is the same for each, and has the folder's name for its heading. With the setting off (`dock.newestFiles`,
one setting for all of the folders) the click opens the folder.

**The folder itself is read,** and not the index that Search asks, because a file has to be there as soon as it
has arrived. The page names the dock's item and the core knows its folder: Downloads, or the path of the kept
one. What came last is told from the later of two dates, when the file was made here and when it was
written: a file that was unpacked or copied keeps its old date for the second. Hidden files, leftovers and
downloads that have not finished are left out. Reading takes some milliseconds. If it takes longer than 0.8
seconds, say because the person keeps the folder on a server that has gone away, the folder is opened
instead and Windows says what is wrong. Each look is a thread of its own. None is made for a folder whose last
look has not come back, and at most four are there at a time (`slots.rs`).

**The page is told names and kinds, never a path.** As with Search, it names a file by the number of the list
and its place in it, and the core looks that up. What would run when it is opened is shown in its folder. The
list goes when the panel does, and with it the way to anything in it. Space shows a file of it large, see
[Quick Preview](#a-look-at-a-file-with-the-space-bar).

**The pictures** are the ones Windows makes for the folder's own window, asked for one by one once the panel is
on the screen, so that a large film does not hold it up. Up to three threads make them for one list, and nine
in all (`pictures.rs`, which makes those of Search's pane as well). Until a file's picture has come, and where
there is none, the page shows that of its kind. A file whose contents are not on this computer but in the cloud
is never asked for its picture, since that would fetch it.

### The arrangement of the App Grid

The App Grid has the installed apps by name until the person moves one. From then on it has an order of its
own, and folders. The page does all of it (`ui/src/surfaces/grid`, with the rules in `ui/src/lib/grid`).
After each change it sends the whole arrangement to the core (`arrange_apps`), which tidies and keeps it.

**What is kept are the ids of the apps, in their order.** Those of apps that are not installed at the moment
stay among them: an app that is being updated is away for a while, and has to find its place again. A new
app goes where its name belongs, or to the end once there is an order of the person's own. As long as
everything is by name, nothing is kept.

**The order does not depend on the shape of the grid.** Pages are not kept, and neither is a count of rows
or columns. The list holds apps and folders and nothing else, and the page works out from it, for the display
and the choices it has, which app stands on which page (`planOf`, `gridShape` and `paginate` in
`ui/src/lib/grid`). So a person who chooses larger icons, 4 columns or 3 rows, or who opens the grid on another
display, moves the same list onto other pages, and going back gives the same pages and the same folders (a test
holds it). Were a page kept as a list of its own, the first change of size would leave apps with no page to
stand on.

**It is not among the settings that every page is told,** because it can be long and only the App Grid wants
it. In the file it has a place of its own beside them, and the page asks for it together with the apps
(`app_grid`). The apps that are hidden from the grid are kept in the same way (`gridHidden`).

**What the person chooses** is in `appGrid.*`, and is only a choice of how that list is shown.

- **The frame** (`frame`) is the whole display, or a sheet in a window: at most 1080 by 760 CSS pixels, in the
  middle of the room that the dock leaves, with the filter field, the icons and the dots of the pages on it.
  The sheet has the glass of a panel, always dark so that the names are light, and the core cuts the picture
  behind it as it does for a panel (`pane_of` and `held_as` in `overlays.rs`). The page fetches the piece that
  draws liquid glass, and its lenses, only for a sheet in a window that has liquid glass (`loadGlass` in
  `Grid.svelte`), never for the whole display or for frosted glass. A press beside the sheet puts the grid away;
  one on an empty place of it does not. In a Windows contrast theme the dots are all in the text colour, the page
  that shows at full strength, so that they are seen on a light theme too.
- **The icons** come in four sizes (`size`: 0.78, 1, 1.25 and 1.5 times what the display gives by itself),
  with a number of columns (4 to 10) and rows (2 to 7) that can be left to the display, and names that can be
  switched off (`names`). Without names a name shows for the icon that is pointed at or picked, and a screen
  reader has all of them. Left to itself the grid fits as many as it can, at most 8 by 6 (10 by 7 with the
  smallest icons). A number that was chosen stands: the cells are stretched, to 1.35 times at most, or
  squeezed until it fits, then the icon is made smaller, down to 40 pixels, and only a display that cannot hold
  even that has fewer. No cell is cut off. Where a display is too low for even one whole row, the icon is made
  smaller for that as well, the cell comes closer to it, and a sheet in a window comes nearer to the edges of the
  display (8 pixels at the least, 40 where the row fits). Wherever a row fits and nothing is chosen, the numbers
  are exactly the ones that the grid had before there was a choice. The sums are `gridShape` and `layOut` in
  `ui/src/lib/grid/layout.ts`, and the small picture of the display at the top of the App Grid page in Settings
  is drawn with the same ones, so that it shows what the grid will do.
- **The background** (`background`) is the wallpaper, dimmed, or a plain colour with no picture at all (the
  core cuts none then). **Darkness** (`darkness`: less, usual or more) says how much the wallpaper is dimmed.
  The core cuts the picture for it (`Surface::Grid`; the numbers are the `grid` rows of `glass_steps.json`,
  which a test holds equal to the tints that the page draws). Only "less" holds the picture under a limit
  (108 on a scale of 255), so that the names can still be read on a pale wallpaper. The other two are what the
  grid always had, to the pixel. In a window the picture is held as that of a panel is, and the tint lies
  round the sheet.
- **Where it opens** (`page`) is the first page, or the page that was left. A page number cannot be kept, for
  the reason above, so the grid says which app was first in view when it was put away (`grid_at`, kept in memory
  only and gone with the program), and finds the page that has that app when it opens again. It waits at most
  150 milliseconds for the apps before it picks the page.

**Hidden apps.** An app can be hidden from the grid in its right-click menu, and shown again there or from
Settings, which lists them with a Show Again button each (`grid_hide`, which only the grid and Settings may
call; an app must be installed to be hidden, and 2,000 is the most). It keeps its place and its folder, as an app
that is being updated does: the page draws the names of the apps that are not hidden and arranges with the names
of all. A typed text in the grid still finds a hidden app, and so does Search, whose list never says that an app
is hidden. The last 30 changes, which can be taken back, take the hidden state with them.

**The dock stays in front** while "Keep the dock in view" is on (`appGrid.dock`, the usual choice): the core
raises the dock's window over the grid (`overlays::keeps_dock`), and an app that is dropped on the dock is kept
there. When the grid opens, its page is told which strip of the display is the dock's (`dock` in
`surface://show`). From that it works out where every icon is at rest, with the dock's own rules. What is held is
drawn by the grid, so it would vanish behind the dock. That is why it stops short of it, and a mark shows the
place it would get. The arrangement stays as it is, since an app can be in both. With the choice off the grid
does not raise the dock, and keeps free only what lies beyond the dock's strip, which is the taskbar where one
is left. It offers no drop on the dock and no mark then; an app goes to the dock from its menu.

- **A mouse or a pen** lifts an app after 5 pixels, **a finger** once it has rested on it for 0.38 seconds.
  A finger that moves sooner turns the page.
- **Beside an app** the others make room after 0.09 seconds. **Over the middle of one** it takes 0.2 seconds
  until a drop would make a folder, so that nobody makes one in passing.
- **Whatever can be dragged can also be done without dragging:** with Ctrl and an arrow key, or in the menu
  of a right-click. Screen readers are told each change, and what a choice in that menu did (kept in the dock
  or not, taken out of a folder, ungrouped, sorted, hidden). Taking the last app out of a folder closes the
  folder, and the keyboard, where it was in use, goes on from that app. The last 30 can be taken back until the
  grid is put away.

### All windows at once

All Windows is an overlay like the App Grid. It has a live picture of every open window, or of those of one
app, and goes to the one that is chosen. Windows draws these pictures as it draws the ones next to the dock,
with the same two consequences.

**The windows themselves are not touched.** Nothing is moved, shrunk or minimised. When the view comes up,
every picture lies exactly over its window and a picture of the desktop is behind them, so that nothing seems
to have changed. Then the pictures glide to their places while the desktop fades into the blurred wallpaper.
When the person leaves, they glide back, the chosen one in front of the others, and the view is put away once
they are there. If it fails half-way or the program is ended in the middle of it, there is nothing to put
back.

**The page lays them out, the core moves them.** The page is told which windows there are and where each is on
the screen (`overview` in what an overlay is told when it opens, `overview://windows` when they change
meanwhile). It finds rows in which every window keeps its shape and is about where it is on the screen, with
small windows drawn less small than large ones (`ui/src/lib/overview.ts`), leaves a place free for each
picture, and answers where those are (`overview_places`). The core has Windows move the pictures there, one
step for each time the screen is drawn. The page cannot do that part, because each step would first have to
travel to the core. What the page draws itself, the titles and the ring around the chosen window, comes when
the pictures have arrived and goes before they leave.

- **There is one view, on one display,** with the windows of all displays.
- **A minimised window** has no place on the screen that its picture could come from. It appears in its place
  in the view, drawn faintly.
- **The picture of the desktop** is one of Explorer's own desktop window, with the icons. Programs that move
  the wallpaper put the icons in another window. Then the picture is left out, and the view fades in instead.
- **No more than 100 windows** are shown.
- **With no window to show,** the view says "No open windows". The line that says it is in the page all the time
  and empty until then, so that a screen reader hears it when it fills.
- **When Windows is set to show no animations,** the pictures are in their places at once.

### Going from app to app with Alt+Tab

The App Switcher is a sheet with an icon for each open app, which Alt+Tab opens in place of Windows'
own list of windows. It is off until the person switches it on (`overview.appSwitcher`, on the page
Keyboard Shortcuts), and until then it has no window, no thread and no part in the keyboard hook.

**What a key means is decided without Windows.** Alt+Tab belongs to the system and cannot be had as
a hot key, so the keys come from [the keyboard hook](#the-windows-key). A small machine
(`wowos_shell::switcher::Machine`) decides from plain values whether to keep a key and what it asks
for, so every order of presses and releases that a person can produce can be a test. It holds to two
rules. Alt always reaches the app in front. And a key whose press was kept has its release kept too,
and no other key has: no app is left with a key that is down and never comes up. Tab, the arrow
keys, Home, End, Enter and Escape are kept while the switcher is open. Any other key goes to the app
in front and puts the switcher away, so Alt+F4 does what it always does. A key that another program
types is not looked at, except for the release of Alt: with a program that turns the Windows key
into Alt, that release is typed. When it is not a key that ends it but a click on an icon, the
machine is told (`KeyHook::switcher_over`): the keys are the app's again though Alt is still held,
and another Tab opens it anew.

**The core has the choice, not the page** (`switcher.rs` in the shell). The hook's thread passes
each step on and goes back to the keyboard. The core knows the open apps in the order in which they
were last used (`Snapshot.used`, kept by the tracker; an app with all its windows minimised comes
after the others) and where the choice stands. So letting go of Alt goes to the right app whatever
the page has drawn by then, and also when the page is not there. A press shorter than 0.12 seconds
goes to the app before and draws nothing.

**Who is in front is asked of Windows at the first Tab.** The tracker's word is not enough for this.
With Settings in front it goes on naming the app behind it, as the menu bar does, but someone who
presses Alt+Tab there wants that very app. And it hears of the app that a quick press has just gone
to a moment later than the next quick press can come.

**The sheet never takes the keyboard.** It is a surface like the previews next to the dock and not
an overlay like Search. The app in front keeps the keyboard until the person lets go, and does not
notice anything. The icons get smaller before the sheet gets wider than nine tenths of the display,
and there is never a second row. With more apps than fit even then, the row moves along with the
choice.

**A release that nobody saw** leaves nothing open. The hook is not called on the locked screen, nor
while the window in front runs as administrator. So while the switcher is open the core asks Windows
every 40 milliseconds whether Alt is held, and gives the opening up, going nowhere, once it has been
up for 0.4 seconds without a word from the hook. The machine does the same at the next key.

Known limits: in front of a window that runs as administrator, and while
[a game has the display](#full-screen-apps), Alt+Tab opens Windows' own list. An app whose windows
are all on another virtual desktop is in the row, as it is in the dock, and going to it goes to that
desktop. WowOS's own Settings is not in the row.

### A look at a file with the space bar

Quick Preview shows the file that is selected in File Explorer, or on the desktop, when Space is pressed
there. The arrow keys go on to other files, and the preview follows. Space or Escape puts it away.

**Explorer keeps the keyboard.** The preview's window never takes it, so in the list of files everything goes
on as always. Windows says that something else is selected there, and WowOS asks Explorer what it is.

**Space is held only where it is meant.** It is an ordinary hot key, held only while a list of files has the
keyboard, and given back at once when another window comes to the front or a name is being changed
(`space.rs`). But a key that everybody types must never go missing:

- The thread that holds it waits for nothing. Others ask Explorer, which can take its time.
- Windows says which window comes to the front 0.1 to 0.2 seconds before it is there, and often says nothing more.
  So what counts is the window that Windows has named, and not the one that is in front when WowOS looks.
- When Space comes, WowOS looks again who it is for. If that is not the list, or if nothing is selected in it,
  Space is typed once more for whoever has the keyboard.
- Letters typed in a list find a file by its name, and names have spaces in them. WowOS does not see the
  letters. But when something else comes to be selected, and neither the mouse nor a key for moving in the list
  has done it, then a letter has. For a second after that, Space goes to Explorer.

**Search and the newest files of a folder in the dock use the same preview,** and no key is held for them.
There the list is a page of WowOS's own that has the keyboard anyway, so it asks for the file itself
(`preview_file`), by the number of the list and its place in it, and again whenever another file is chosen
([look.svelte.ts](../ui/src/lib/look.svelte.ts)). In Search the key is Ctrl+Space, because Space belongs to what
is typed.

- **The preview goes with its list.** What is shown is noted down while the list is held open, so the end of the
  list always comes after that, and puts away what it finds.
- **The page hears when it has gone,** together with the number of its own last request, and so knows whether it
  has asked for something else since.
- **A click in the preview** takes the keyboard from the list, because this time both windows are WowOS's. The
  list gets it back at once, and is not closed as it would be if the person had gone somewhere else.

**Anyone may have made the file,** and WowOS's pages can start programs. So the page itself is given nothing
but text, and pictures that Windows made:

| What it is | What is shown | Where |
|---|---|---|
| A text of any kind, told by what is in it | Its first 256 KB, as plain text | In the page |
| A photo, or another file that Windows has a picture of | That picture, as large as there is room for and never enlarged | In the page |
| A film, a sound, a drawing (SVG, or a picture that may move), a PDF | The file itself, drawn by the web engine | In a frame |
| A folder, a program, or a file that nobody has a picture of | Its icon, kind, size and date | In the page |

The frame is from another site (`http://quick.localhost`) than the pages, so the engine gives it a process of
its own, and if that fails only the preview goes. For a PDF it holds the engine's own viewer, and for the others
a small page ([frame.html](../ui/src/surfaces/quick/frame.html)) that can load the one file and nothing else. A
command that something in there might call is refused, because each call says which site it comes from
(`for_our_pages` in [main.rs](../src-tauri/src/main.rs)).

**No path reaches the page or the frame.** Both know the file by a word that WowOS makes up for each look at
it, and the word means nothing once the preview has gone.

**Reading may take a while,** from a disk that sleeps or a server that has gone away. Each look at a file has
its own thread, there are at most three, and only what the newest has found is shown. If more is still to come,
the page shows the icon until then.

- **A PDF with a password** would bring up the engine's own box for it, in which nobody could type, because the
  keyboard is in Explorer. So WowOS looks into the PDF first (`pdf.rs`), and says in place of it that there is a
  password. One that only forbids copying or printing opens without a password, and is shown.
- **A large file** does not have to be read as a whole. Films and sounds are handed over in pieces as they are
  played. A drawing or a PDF of more than 64 MB is shown as the picture that Windows has of it, because the
  engine would hold all of it in memory.
- **A file that is only in the cloud** is not fetched. The preview says that it is not on this computer.
- **From file to file** the preview grows when it has to and never shrinks, because a window that jumps at every
  file is hard to look at. What is there stays until the next file has been drawn.

### Dropping files on the dock

While something is dragged, the program the drag began in asks the window under the pointer again and
again what would happen if it were let go now, and it waits for each answer. So the dock's window is
registered from a thread of its own, and that thread does not wait for the interface.

**Which icon is under the pointer** only the page knows, because icons grow and move. The core tells it
where the pointer is (`dock://files`) and the page answers with the item that is there (`files_aim`).
Until that answer comes, the one from a frame or two before counts. When the files are let go the page
is asked once more, for exactly that point, and has half a second. Without an answer nothing is done,
rather than something with the wrong app. While nothing but folders that the dock can keep is dragged, the
page may name a place between two [kept folders](#folders-kept-in-the-dock) in place of an icon (`place`
in `files_aim`), and the icons there make room.

**What becomes of the files** the core decides. The page hears only which item or place takes them, and no
path reaches a page or the log.

| Dropped on | What happens |
|---|---|
| An ordinary program | It is started with the files on its command line, after the arguments its shortcut has. This is what Windows does with files that are dropped on a shortcut. Whether it can open them only the program knows |
| An app that came as a package | Windows opens the files with it. Only kinds of file that the app is registered for are taken |
| Downloads, the Recycle Bin, a folder kept in the dock | Windows' own drop handler for that folder moves or copies the files, asks when a name is taken, and can undo it. WowOS never moves, copies or deletes a file itself. A kept folder on a server takes nothing until a thread of its own (`wowos-ask-place`) has found that the place answers |
| A place between two kept folders, when only folders are dragged | They stay in the dock. Nothing is done to the folders: only the dock's list changes |
| Anything else, the date tile among it | Nothing is taken |

- **The paths come from another program.** A path goes on a command line only between quotes, as a full
  path, and only if it has no quote and no control character in it. Programs whose command line is a
  language of its own, such as command prompts and script hosts, are never given one.
- **A folder that is dragged in to stay** is looked at first (`folders::look`): it must be a folder, and its
  path a full one of at most 1,024 bytes without a control character. A server may be slow to say so, which
  is why this is done on a thread of its own. Until it has, nothing is taken as a folder to keep, and when the
  files are let go the dock waits for it no longer than 0.3 seconds.
- **An app never "moves" what it is given**, whatever keys are held: a program that is told its files were
  moved may delete them.
- **A program that lets its files be read later**, as a browser does with a download, is not kept waiting
  while they are put into a folder. The others wait, as they would for a folder's window.

Held over a running app for 0.7 seconds, the files bring its windows forward, one after the other, so
that they can be dropped in one. The keyboard stays where it is.

### Starting and opening

Handing something to Windows can wait for minutes: a program on a server that has gone away, a
document whose app hangs. Each start and each opening therefore has a thread of its own that
holds a numbered place, at most four starts and three openings at a time and one for each thing. A
start that finds no place is dropped, and the click can be made again. What is started starts in the
folder of its program or document: in WowOS's own it would keep that folder in use for as long as it
runs. If a start fails, the icon shakes once and the dock says for five seconds which app could not be
opened: next to its icon, or next to the middle of the dock for an app that has none there. Screen readers
are told the same. Windows' own error box is not shown.

### Force Quit

Force Quit asks first, in a window of the core's own, and looks the processes up again after the
answer. The words come from the page, and if they do not name the app the core adds its name. It
never ends the shell's process (the one behind File Explorer's windows), the frame that hosts
Store apps, a Windows system process or WowOS itself.

## Icons

Icons are fetched from Windows at the size asked for, trimmed so that a row of them looks even, and served
to the pages at `http://icon.localhost/<key>?s=<size>`. A key is an app the shell knows, one that has sound
while the Control Hub lists it, one of the dock's own pictures, a folder kept in the dock, or a kind of file.
Any other key is answered with a stand-in and Windows is not asked, so a page cannot use this address to
make the program read a path. A kept folder's key is its id (`folder:` and a word that is made from its
path), and the core has the path in its own list, so the page never does. Windows' picture of the folder is
asked for, with the same wait and the same rest for a place that does not answer as for a program. Where it
gives none, because the folder has gone or its place does not answer, a plain drawn folder stands in.
The picture of one file in the panel of newest files, or in the pane of Search ([Search](#search)), has a key of
its own, a word that the core made up for it (`file:<word>`). It means nothing once the panel has gone or Search
is put away, and any other word is answered with nothing.

**An app's picture has two looks,** and the person chooses one (`appearance.appIcons`). `plain` is Windows'
picture, trimmed to fill its square. `shape`, the usual one, puts it on a tile of one shape and size
(`wowos_shell::tiles`). A picture that is a tile already, nearly square and covering at least 98 % of our rounded
square, fills ours and is cut to it. Any other lies on a light tile, about three quarters of it by its longer side, or
on a dark one when its own outline is nearly white. Folders, files, kinds of file, the folders kept in the dock and the
dock's own pictures are never put on a tile. For a program that has only a small picture, Windows draws a thin frame
round it to fill the size asked for; the picture is taken out of that frame first, in either look, and is made larger
before it goes on a tile, so that the rim of the tile is as crisp as any other.

A page asks for the look in the address (`&look=shape`), and an address that says nothing gets the plain picture. The
core keeps each look under a key of its own. The address changes with the setting, so a page is never shown the other
look from what the web engine has kept.

Asking for an icon takes a quarter of a second on a bad day, and for a program on a server that
does not answer it can take a minute and cannot be cancelled. So `wowos-icons` takes the requests in
turn, hands each to a helper thread, and waits at most 4 seconds, or 0.3 for a place that may not
answer. What it does when the wait is over:

- **It answers with a stand-in** that neither side keeps, and lets the helper finish on its own.
- **It remembers the place, not the program.** Five programs on one dead server hold up one
  helper, and the other icons are not delayed. A place that did not answer rests for a minute,
  then twice as long each time, up to half an hour. A network that comes back ends the rest.
- **It owes the page a better answer.** When asking again can give one, the pages are told which
  keys (`icons://changed`) and ask for just those.

Real pictures stay in memory for the session, up to 64 MB, oldest out first.

## Search

Search has no index of its own. What it finds comes from two places:

- **At once, in the page:** apps, open windows, pages of Windows' Settings and of WowOS's own, single settings
  of WowOS, actions, sums and unit conversions. The page has the lists already and ranks them with plain rules
  that can be explained and tested (`ui/src/lib/search`). Each source is read apart (`fromSource` in
  `lib/search/guard.ts`): one that throws gives no rows and is named once in the console, and the others stay.
- **A moment later, from the core:** files and folders by name, from the index Windows keeps
  anyway (the `WSearch` service). WowOS uses no memory or disk for one.

Finding files is built so that a slow index is never felt:

1. When typing pauses for 150 ms the page leaves a numbered request (`find_files`) and goes on. One
   thread, `wowos-find`, takes the newest and forgets the others.
2. `wowos-files` asks the index over a connection it keeps for two idle minutes. A search has 0.9
   seconds and answers with what it has by then. A thread that has been inside Windows for ten
   seconds is given up and replaced, at most three times over.
3. The answer is an event with the request's number and text and at most five rows. The page
   believes it only if both still match what is typed.
4. The rows are added below what is there. A file is never what Enter opens by default, and a
   click within a third of a second of a row moving under the pointer does nothing, so a late
   answer never changes what a key or a click does. Where nothing but files is left, because the web
   row is off and nothing else matched, no row is chosen and Enter does nothing until a key has chosen one.

**A page of Settings is found by its name and by a line of other words** in the string table
(`search.page.<id>.also`), so "add or remove programs" finds Installed Apps. Words that only say that a setting is
wanted ("settings", "change", "open": `search.page.idle`) are looked past, but never when they are all that was typed. A page of WowOS's
own Settings stands a little ahead of the page of Windows about the same thing. Windows' pages are opened by their `ms-settings:`
address, ours by a word that the core knows (`settings:dock`). Three tools of Windows are in no list of apps: Device Manager, Disk
Management and Advanced System Settings. The page sends the word of an action, and the core has the file for each word (`actions::tool`) and
opens it by its whole path in Windows' system folder, so no other program of that name can take its place.

The page never sees a way to open a path. It sends the number of the answer and of the row, and
the core looks the file up in its own list of what it showed. Documents and folders open.
Anything that would run (programs, scripts, installers, shortcuts, disk images) is shown in its
folder instead. Ctrl+Enter shows a file that Enter opens in its folder, and the chosen row says so in the place of
its kind, except in a list of 520 pixels or less, which keeps the kind and the room of the name (`.hint` in
`Search.svelte`). Program folders, hidden items and package folders are left out of the results.

Sums and conversions read and write numbers the way Windows' regional format does. US and
imperial units are labelled as such.

**Its size, place and rows are the person's choice** (`search.size`, `place`, `rows` and `look`). The core places
the window (`layout::search_box`, called by `overlays::rect_for`) and cuts the glass behind it for that window, and
the page draws the box in it, so the two must agree to the pixel. The page has the same sums (`searchBox` in
`ui/src/lib/search/box.ts`), and the tests of both languages read one table of cases (`search_box_cases.json`, 23
cases). The stage, which has no core, places its own window with the page's sums.

- **The box** is 560, 680 or 820 CSS pixels wide (small, usual or large), and 300 more with the preview pane. Its
  field is 48, 56 or 64 high and each row 38, 44 or 50, with 6 to 12 rows (10 at first) and 24 below the last. The
  best matches fill all of the rows but two, and the files come after them. The type in it grows with the size.
- **The window** is the box with 28 on every side for its shadow, in the middle of the display and cut to it. The
  box stands 12 below the menu bar of that display ("Under the menu bar"), or 19 percent of the way down the
  display ("High on the screen"), or 36 percent ("In the middle"). The window begins 28 above the box and never
  above the display, and a display without a bar counts its top edge as the bar's bottom. Where a display is too
  small the window is cut, and the list is as long as there is room for, in whole rows and at least one. The box
  also ends 12 above a dock along the bottom that keeps room for itself. The core tells the page which strip is
  the dock's, as it does the App Grid (`dock` in `surface://show`; `above_the_dock` in `overlays.rs`), and the
  page does the sums (`dockTopOf`, `rowsShown` and `listHeight` in `box.ts`), which the table of cases does not
  hold. A line of words between the rows (the heading over the files or over what is opened often, or what there
  is to say in place of files) takes its height from the same room (`lineHeight`), so that the last row is whole
  then too. The picture of Search on its page of Settings (`pictureOf` in `lib/search/picture.ts`) uses the same
  sums for the rows.
- **The usual choices** give the window that Search always had: a box of 680 by 520 in a window of 736 by 576, 19
  percent of the way down.

**The pane** is the other look (`search.look`, "List with a preview"): beside the list it shows the row that is
chosen. For a file it has the picture that Windows has of it, its name and kind, its size and date, how many
things a folder holds, how large a picture is in its own pixels, the beginning of a text (8 KB), and the app that
opens it. For an app it has the titles of its open windows, six at most, and for a sum the sum large. Anything else
has its name and kind. The pane is one labelled region and is not read out as it changes, since that would speak at
every key press.

- **The core reads the file, the page only asks** (`peek_file`, `peek.rs`). The page names the file by the number
  of Search's list and the row, as it does for every file, and only Search may ask. What is told is what Quick
  Preview shows, and nothing is opened. Nothing is read from a file on a server or in the cloud: the answer is only
  that it is not on this computer, and the pane says so.
- **Typing never waits for it.** A row has to stay chosen for 120 ms before a look at it is asked for, so a key
  held down over the rows asks for none, and an answer that comes for a row that is not the chosen one any more
  is dropped without a word. The core takes two looks at a time, each on a thread of its own. The page keeps
  the last 24 answers until Search is put away.
- **The picture** is asked for by a word of the core's own (`file:<word>`), as for the newest files, and is made
  by the painter of `pictures.rs`. The words are those of one list at a time and go when Search does.

**What it finds can be switched off in parts** (`search.windows`, `pages`, `actions`, `answers`, `files` and `web`):
open windows, pages of Windows Settings, actions, sums and unit conversions, files, and the row that searches
the web. Apps and the dock's own places are always found, and so are the actions that only open a part of WowOS.
Another Wallpaper is offered only while WowOS draws the wallpaper. With the web row off, Enter never starts a web
search, a bare name such as "example.com" is not guessed to be an address (one written with https:// or www.
still is). With nothing found the box shows the field and one line, "No results". The line waits while an answer
about files is still to come (files are on, the core has not given up, the text is long enough to be asked
about, and its answer is not yet taken; a request that the core refuses counts as answered), so that it never
stands over rows that are about to arrive. Its place stays, and the box does not jump. With files off it is there
at once (`awaiting`, `refused` and `settled` in `lib/search/files.ts`).

**Single settings of WowOS are rows of Search.** From the third character typed, the page loads the index that
Settings searches with (a chunk of its own, asked for once, so that a person who only opens an app never pays for
it) and offers up to three rows, written "Page: Setting". A row must score at least 54 there, a title or one of
its other words and not only its note, and the "Reset This Page" rows are left out. They stand below what matched by
name, with at least one place kept for the best of them. A choice runs `settings:<name>`, which opens Settings at that
row. Search is not put away first, since Settings takes its place by itself. These rows are never learned.

**The web engine** is Bing at first, or Google, DuckDuckGo, Brave, Ecosia, Startpage, or "Your own address"
(`search.webEngine` and `search.webAddress`). An address that the person types is held to rules, since the words
typed go to it. It is an `https` address of at most 500 characters, without spaces or control characters. Its
host is made of names of letters, digits and hyphens with at least one dot. A browser reads a host that ends in
digits or in a hexadecimal number (`0x1f`) as a number, so such a host must be a proper IPv4 address: four numbers
up to 255, none with a leading zero. A port from 1 to 65535 may follow it, and no user name stands before it. `%s`
is where the words go, once and behind the host, and every other percent sign has to begin an escape such as
`%20`. The core holds the rule (`web_address_fits`), the page holds it too (`webAddressFits` in
`ui/src/lib/search/engines.ts`), and one table of cases (`web_address_cases.json`, 81 cases) holds both, and the
stand-in, to the same answers. A change that carries an address that does not fit is refused with the code
`web-address`, and one that comes in a file that is read is dropped, so that none is ever taken as it stands. The
words are percent-encoded into `%s`, and neither the name of the engine nor the address of a search can fail
(`engineName` and `webSearchUrl`: a pasted text with half of a surrogate pair gets the replacement character).
Without an address that fits, Search uses Bing and says so on the row. The address is one of the settings that a
saved settings file leaves out.

**One word that nothing knows no longer empties the list.** If nothing answers the whole text, and exactly one
word of it answers nothing at all, that word is let go of, provided that what is left matches at least the start of
a word: "chrome zzz" is "chrome". What is found that way stands twelve points lower. It is not done beside the
answer to a sum, nor for two unknown words, which are not a slip but nonsense. The field of Settings does the same
("clock zebra" finds the clock), and the rows of single settings in Search come from it.

**Learning is off at first** (`search.learn`), and what it keeps is small. While it is on, a row that is run is
reported by its own key (`note_used` in `used.rs`, from Search alone), and the core keeps only what is harmless:

| Kept | As |
|---|---|
| An app that is installed or in the dock | `app:<id>` |
| Files, Downloads or the Recycle Bin of the dock | `item:<place>` |
| A page of Windows' own Settings, in its short form | `setting:ms-settings:<page>` |
| One of eight actions that only open something of WowOS's or change the look, among them dark mode, Show Desktop, the Control Hub, Today and Another Wallpaper | `action:<id>` |

Never a file, a window, a sum, anything that was typed, a web search, a power action or quitting. At most 300 entries
are kept, each with a weight and the day of its last use. The weight of an entry halves for every 30 days that it
is not used, and every use adds one. The list is in `used.json` in the folder for this computer's own files, which is
read the first time it is needed and not at start, and a file that cannot be read is an empty list. When Search
opens, the core tells it the 100 heaviest, and none while learning is off. Switching learning off, or "Forget" in
Settings, deletes the file, the copy beside it that a cut-short write may have left (`used.json.tmp`), and the
list in memory. A use that is being kept at that moment cannot bring the list back, since it is kept while the
list is held. The switch is one of those that a saved settings file leaves out.
The page checks what it sends by the same rule, so nothing is sent that would be refused.

Habit counts for a little among matches that are about equally good: a weight `w` adds `14 w / (w + 3)` points,
which is never as much as 14 however often something was opened. A name that begins with what was typed keeps all
of them. One that only has the text inside it comes at most just below the least that a beginning can score, so
that an app that is opened all day never passes one whose name begins with what was typed. With "Show what I
open most" under Before you type (`search.start`), Search shows the six that weigh most, headed "Opened often",
before anything is typed, and a stray Enter starts none of them.

## The Control Hub

**What it shows comes with the state,** like everything in the menu bar, and is read by `wowos-status`. There are two
exceptions. The list of apps that have sound takes about 20 milliseconds to put together, so it is read
only while the page about sound shows it or is on its way (`watch_sound`), and the core ends it with the hub, whatever
the page does. The readings of the processor and of the memory are read only while the Controls page shows them
(`watch_load`), and are ended with the hub the same way; see below. The hub has up to three pages: Controls, the page
about sound, which Controls leads to and which has a way back, and, for a person who has the day as a tab, Today
(see "The day in the hub", below).

**What the hub shows** and in what order is the person's choice, kept in four settings: `hub.look`, `hub.modules`,
`hub.switches` and `hub.today`. The look is one of the words of `hub.look` in the settings table, and the first of them is the
usual one (the looks are below). The parts (`modules`) are `connections`, `switches`, `display`, `sound`, `playing`, `readings`
and `battery`; the usual ones are all but `readings`. The quick switches are `dark`, `awake`, `lock`, `desktop`, `nightLight`,
`quiet` and `hotspot`; the usual ones are `dark` and `awake`. A list is in the person's order and may be empty. The core keeps
each known word once, in the order given, and drops a word that this version does not know whenever it cleans or reads the
settings (`clean_words` in `settings.rs`; the words are `HUB_MODULES` and `HUB_SWITCHES` in `model.rs`), so the next save writes
the list without it. A value that is not a list is the usual list. A word of `hub.look` or `hub.today` that this version does not
know is not taken: the rest of the file is read as written, and that one setting comes from the last good copy of the file, or is
its usual word (`tiles`, `apart`); see [Settings](#settings). The stand-in core cleans a list the same way.

**What is drawn** is worked out in `ui/src/lib/hub.ts`, apart from any look, so that every look draws the same things. `blocksOf`
turns the person's list of parts into blocks of four kinds: `toggles` (connections and switches), `levels` (display and sound),
`playing` and `figures` (readings and battery), in the person's order, with neighbours of one kind joined into one block. A part
that the computer lacks is left out and closes its place, so that the parts on both sides of it become neighbours (`lacks`: no
brightness that can be set, no battery, or, for `switches`, no quick switch chosen). A word that is no part, and a second one of
the same, are passed over once more here, since the page is handed whatever the core or the stand-in has. `quickOf` gives each quick
switch its name, symbol and kind. A `switch` has a state (Dark Mode, Keep Awake); a `button` does something once (Lock, Show
Desktop, which close the hub first so that it is gone before they act); a `page` only opens the page of Windows' Settings that
belongs to it (Night Light, Do Not Disturb, Mobile Hotspot), because nothing that Microsoft documents sets them. A right-click, or
the Menu key, on any quick switch opens that page. The readings are one button that opens Task Manager. While it has
the keyboard its name stays as it was, since a screen reader speaks every change of one, and its figures go on
changing on the screen (`steadyName`). A hub with nothing to show says "Nothing is shown here yet." and offers
"Choose what to show", which asks for Settings at the page `hub` (see [The Settings window](#the-settings-window)).

**How the page draws a look.** The frame (`ui/src/surfaces/panel/Hub.svelte`) is the dialog, its keys and its pages, with the
tabs of the day (`Tabs.svelte`) and the day itself (`Calendar.svelte`), which no look knows of. What a press does, the waiting
for a radio, the turns to the page about sound and to the day, and what the core is asked to read are one class, `Hub` in
`ui/src/lib/hub-state.svelte.ts`. What a control says to a screen reader and the keyboard is a shared control in
`ui/src/surfaces/panel/hub/` (`QuickSwitch`, `RadioPair`, `Network`, `Level`, `Mute`, `SoundLink`, `Readings`, `Playing`, `Battery`
and `Note`), the same in every look. A look is one file in that folder. It is given three props, the class, the blocks and
whether the glass is liquid, and it draws each block in the order given, with its own arrangement and classes. What is
drawn stands in the tree where it is seen, so that Tab goes the way the eye does: no look uses `order` or a reversed direction
(`surfaces/panel/hub-looks.test.ts`). It has no logic of
its own: only `Hub` and the page about sound call the core, and a test fails when a look contains `invoke(`. `LOOKS` in `hub.ts` has the
width of the panel, the radius of its corners, its padding and the gap between parts for each look, and the frame passes them on.
`Tiles.svelte` is imported by the frame, so that nothing comes later than it did before there were looks. The others are found by
name (`import.meta.glob`) and loaded when wanted. The chosen look is loaded together with the frame's file, because the panel
measures the hub once, as soon as it is on the page, and a look that came later would be measured empty. A look whose file is
not there, or does not load, is drawn as Tiles. When the person changes the look with the hub open, the new one is loaded and
then takes the old one's place. The glass is read once, from the box that the panel draws round the hub
(`data-material`), because a panel keeps its pane while it is open; a piece of glass inside a look is made only while that is
liquid. Each look writes the keyboard ring again for Windows' contrast themes, which a test checks. The slider of the display and the
sound (`Slider.svelte`; the arithmetic is in `slider.ts`, and `grip.svelte.ts` knows who holds the knob, what is shown meanwhile and what
the core is told when) has four shapes, `bar`, `line`, `upright` and `ring`, so that a look can draw a level as it likes. A knob that
is taken off its middle does not jump to the pointer: it keeps that distance.

**The four looks.** *Tiles* (`tiles`, the usual one) is the hub as it was before there were looks: a tile for each part, two
switches to a row. *List* (`list`) is one slim flat column of rows, with a real switch at the right end of every row that has a
state. *Board* (`board`) is a desk: the keys (connections and quick switches) stand at the left of the faders (display and
sound) wherever the person put them in the list, in one row at the place of whichever comes first, and what is left stands in
rows of its own above or below it, in the person's order (`ui/src/lib/hub-board.ts` works out the rows). *Rings* (`rings`) draws a level as an open ring and a switch that is on as a closed one.

**The day in the hub.** `hub.today` says what a click on the time in the menu bar opens. `apart`, the usual, is the Today
panel, a panel of its own (`Today.svelte`, 292 pixels wide, and no higher than the room that the core gives it,
`clear`; the rest scrolls). `tab` is the Control Hub on a second tab, Today. Settings calls the
choice "Calendar", with the answers "A panel of its own" and "A tab in the Control Hub". The day is the calendar of the Today
panel, the same file (`Calendar.svelte`), drawn anew each time the tab is turned to. Nothing of this is in a look: with `tab`, the
frame puts `Tabs.svelte` above the page, in all four looks. On liquid glass the calendar is a piece of glass where a look has
tiles; List has none, so it gets no lens. The tabs are "Controls" and "Today", in a list named "Pages", with a button beside
them, "Control Hub Settings…", that opens Settings at the page of the hub. The page about sound has no tabs, only its way back.
One stop of the Tab key is on the tab that shows; Left, Right, Home and End choose a tab and turn the page at once, since
nothing has to be fetched for it. The page below the tabs may be as high as before, 620 pixels, and the tabs come on top of
that (30 and the padding of the look), as far as the display allows. Without `tab` nothing is drawn that was not drawn before.
If the setting is changed to `apart` while Today shows, the hub shows Controls.

**What asks for which page.** With `apart`, the clock asks for the Today panel and the symbol of the hub for the hub. With `tab`,
the clock asks for the hub on Today (`{ kind: 'hub', page: 'today' }`) and the symbol for the hub on Controls. The Search rows
"Control Hub" and "Today" open the same panels under the same buttons, by way of the core and the bar (`bar://open-panel`); if
the symbol of the hub is switched off in `bar.items`, the hub opens under the clock. The date tile in the dock always asks for the
Today panel, at the tile, whatever the setting is. With `tab`, a press on the other button while the hub is up only turns its
page: if the box, its glass and the place are the same, `Panel.svelte` keeps all three and puts the new page in (`goesOn`; the
whole reason is in [Panels and overlays appear already drawn](#panels-and-overlays-appear-already-drawn)). A close and a new
opening would put the box away, take the picture of the glass again and play the entrance again. For the same reason the bar
keeps the place where the hub first hung (`hangs`), so that it does not jump from the symbol to the clock.

**How the bar knows which button to light.** Only the window that opened a panel is told of its page. A tab pressed in the hub
calls `panel_page` with the number of the panel and the page. The core sends `panel://page` to the window that opened that panel
and to no other (`Panels::turned`), and only while the panel is the open one. `openPanel` in `ui/src/lib/panel.ts` hands the
page to the bar, which lights the clock for Today and the symbol for Controls (`follow` in `Bar.svelte`); a press on the lit
button closes the hub. The bar is told only of a tab that a person pressed, not of the page that it asked for itself. A hub
whose page was turned and whose size did not change still reports `panel_ready`, since the core places the window and gives
it the keyboard by the number of the panel.

**What is read while the day shows.** The readings of the processor and the memory are asked for only while Controls shows them
(`wantsLoad` in `Hub`), and the list of apps with sound only while the page about sound shows. A tab chosen while that page is
on its way ends its watch (`show`). When the bar asks for the hub again, the core ends both (`closed` in `panels.rs`), and
`goOn` asks anew for what the new page needs. So Today reads nothing of its own: only what the menu bar reads all the time
(`wowos-status`) goes on, and the calendar takes the date once, when it is drawn.

**Where the tests are.** The model: `ui/src/lib/hub.test.ts` (it also holds the keys of `LOOKS` to the words of `hub.look` in the
settings table), `ui/src/lib/hub-board.test.ts`, `ui/src/lib/slider.test.ts` and `ui/src/lib/grip.test.ts`. The class, with its
turns to the page about sound and to the day: `ui/src/lib/hub-state.test.ts`. The frame, the looks and the controls, and how the
panel's window follows a page that was turned: `ui/src/surfaces/panel/hub.test.ts`. The first frame of a hub in the look
that was chosen: `ui/src/surfaces/panel/hub-first.test.ts`. What List, Board, Rings and the page about sound promise,
and that no look draws out of the order of its tree: `ui/src/surfaces/panel/hub-looks.test.ts`. The day as a tab, in
every look and without it: `ui/src/surfaces/panel/hub-day.test.ts`. The menu bar hearing of a page that was turned:
`ui/src/lib/panel-page.test.ts`. The stand-in: `ui/src/lib/mock/hub.test.ts` (the choices put into the settings by
the address of the stage: `look`, `modules`, `switches` and `today`) and
`ui/src/lib/mock/core.hub.test.ts` (the choices as the core takes them, lists cleaned, a reset, `panel_page`). The core: the table
tests in `settings.rs` hold `hub.look`, `hub.modules`, `hub.switches` and `hub.today` to their types and constants, and
`a_file_written_by_hand_cannot_make_the_lists_or_the_seed_hold_what_they_may_not` holds the cleaning of a file that was written by
hand. In `panels.rs`, one test holds that a page that is turned is said only to whoever opened the panel and only while it is the
open one, and one that the two words of a page are the ones the interface uses.

**Wi-Fi and Bluetooth.** Windows lets every program see whether a radio is on. Switching one needs a
permission, which Windows gives, refuses, or asks the person about, so WowOS asks for it when a switch has been
pressed and at no other time. A radio takes a second or two. Meanwhile the switch shows what was asked for, and
goes back to what Windows says when that does not come. If Windows refuses, or a key on the computer holds the
radio off, the hub says so and offers the page of Settings where that can be changed. The calls are declared by
hand in `radios.rs`, because the `windows` crate has them behind a feature that WowOS does not enable.

**Keep Awake** is a power request, which Windows drops when the program ends, however that comes about. Closing
the lid, the power button and Sleep in a menu work as always. It ends by itself when the battery is down to
10 percent. On some laptops Windows ends such requests while they run on their battery, five minutes after the
time that is set for sleep. `powercfg /requests` names WowOS as the one that asked.

**Where sound comes out.** Microsoft describes no way for a program to choose this. WowOS uses the one that
Windows' own settings use (`IPolicyConfig`), as other programs have since Windows 7. A later Windows may not
have it any more. So the answer of the call is not trusted: the core asks which output is used now, and if it
is still the old one after two and a half seconds the hub says that Windows did not change it. The output for
calls goes along, unless the person has given calls one of their own.

**How loud each app is.** Windows keeps a volume for each process on each output. WowOS puts them together to
one row for each app, and what an app plays through the web engine counts as the app's own. The sounds that
Windows itself makes are the last row.

**The readings of the processor and the memory** (`load.rs`) are looked at only while somebody looks. With the hub closed
there is no meter, and nothing is read: all that stays is a pair of counters for `--report`. The page asks for the readings
(`watch_load`) when Controls shows them (not the page about sound, not Today), and the core ends the watch when the hub
closes (`WatchLoad(false)`), whatever the page does. While it is watched, the status thread takes one look a second, on its
own tick. The share of the processor is what was not idle since the look before (`GetSystemTimes`), in whole percent, and
there is none for the first look, which has nothing to compare with, nor for the first after the counters went back. The memory is the share in use and the amount in use and
in all (`GlobalMemoryStatusEx`, declared by hand), in gigabytes with one decimal. The numbers are rounded in the core so that a
reading that has not moved compares equal and is not sent again. If Windows refuses a reading, `status.load` stays empty and
the meter does not ask again for that watch.
`--report` says `load watched=<yes|no> reads=<n>`.

## What the menu bar shows

The bar has a left half and a right half. At the left stand the mark (`bar.logo`), the name of the app in front and, with
`bar.standardMenus`, the menus File, Edit, View, Window and Help. At the right stand the symbols of `bar.items`, in the person's
order, and the clock. The clock is not one of the symbols: it always stands, and it is last. The symbols are Keeping awake, Now
playing, Keyboard language, Battery, Network, Sound, Search and Control Hub, and the usual list has all of them but Now playing. A
word of the list that this version does not know is dropped, as in the lists of the hub (`clean_words`). A symbol is drawn
only when there is something to show: Keeping awake while the computer is kept awake, Keyboard language when Windows names one,
Battery on a computer that has a battery, Now playing while something plays and for a minute after it stopped (`HOLD_MS` in
`ui/src/lib/bar/items.ts`). The other four are drawn whenever they are in the list. Every symbol opens the Control Hub under
itself, except Search, which runs the action that opens Search, and Keyboard language, which is text and not a button
(`PRESS`). `bar.batteryPercent` says whether the charge is written beside the battery, and `bar.spacing` (8 to 24, usual 14)
is the gap between symbols.

**What gives way when the bar is narrow.** The two halves keep at least 24 pixels between them. When they would come closer, the
title of what plays goes first (it is never wider than 160 pixels, and its symbol stays), then the menus, one at a time from the
last, Help first. The mark, the name of the app, the symbols and the clock stay; a long name is cut with an ellipsis. The sums are
`fit` in `ui/src/lib/bar/fit.ts`, from the widths as drawn, and no page is needed to test them.

**The mark.** There are six: arch (the usual), bay, lantern, tide, compass and knot. The last five are shapes of the bar's own
(`ui/src/lib/ui/shapes/bar.ts`). What a click on it opens is `bar.logoOpens`: its menu (the usual), Search, the App Grid or
All Windows. The last three run the actions `open-search`, `open-grid` and `open-overview`, and the name that a screen reader
says for the mark then says what a click does. A right-click on the mark opens its menu in every case. A right-click anywhere
else on the bar opens a menu with a row for each of the eight symbols, ticked when it is in the list, and "Menu Bar Settings…".
A symbol that is ticked on again goes behind the nearest shown one that comes before it in the usual order, or to the front.

**The clock** writes its date in one of five forms (`bar.clockForm`): short, which is what the bar always told (Thu, Dec 24),
day, weekday, numbers and long. `Intl.DateTimeFormat` writes it in the person's regional format, so the order, the names and
the digits are the region's own (`ui/src/lib/bar/clock.ts`). With `bar.clockStacked` and `bar.clockDate` the date stands under the
time, on two lines, when the bar is at least 26 pixels high (`bar.height` is 22 to 40, usually 28); a lower bar keeps one line,
and Settings says why. A click on the clock opens the Today panel, or the Control Hub on Today ("The day in the hub", above).

**The look of the bar** is `bar.look`: `full`, one strip, or `rounded`, which is two pieces, the left half and the right half, each
with glass of its own (see [Glass](#glass) for the geometry). The window is still the whole strip, so a click in the gap between
the pieces belongs to the bar. The pieces and the clock on two lines were tried in the program by a script, on one computer
with one display. Nothing of the bar was tried by hand, and several displays were not tried.
## Glass

Web content cannot see the desktop behind its own window, and the system's own backdrop
materials turn solid for windows that are never active, which is exactly what a bar and a dock
are. So WowOS draws its own.

**Two kinds and five strengths.** The glass is either *liquid* (the usual one: nearly clear, and bent along its
edge like a lens) or *frosted* (blurred). Its strength is one of `clear`, `thin`, `standard`, `dense` and `solid`
(`appearance.material` and `appearance.glass`). The menu bar and the dock can have a strength of their own
(`bar.glass`, `dock.glass`: `same`, or one of the five). The colour of the text on glass is `auto`, `light` or
`dark` (`appearance.text`). Solid glass is a flat surface with no picture. While Windows has its transparency
effects off, all glass is solid, as it always was, and the wallpaper is not read for it.

**A pane is what one piece of glass is:** the scheme of its text (`dark` means light text on dark glass), its kind and its
strength (`model::Pane`). `Panes::of` works them out in one place from the settings and from what Windows says: one pane for
the bar, one for the dock and one for everything that opens (a panel, a menu, Search, the previews, Quick Preview, the App
Switcher). With the text on `auto`, what opens follows Windows' theme, and the bar and the dock follow the picture under them, whose brightness
the core measures, with a gap between two thresholds so that a borderline wallpaper does not flicker. All Windows, and the
App Grid over the whole display, are always dark, frosted and `standard`, whatever is chosen, and only `solid` reaches them.
The App Grid as a sheet in a window in the middle (`appGrid.frame`) is a panel like the others: it has the pane of everything
that opens, in the kind and strength that are chosen, but always dark, because the names on it are white (`pane_of` in
`overlays.rs`).

**The pane travels with its picture.** The strips of the bar and the dock in the state (`GlassStrip`) carry their `scheme`,
`material` and `step` beside the address of the picture, and so do the messages that make a surface draw (`panel://show`,
`surface://show`, `previews://show`, `quick://show`, `switcher://show`). What opens keeps the pane it was opened with, and every later cut of
its picture is made for that pane. A change of kind or of strength made while a panel is open therefore changes the next
panel and not a half of this one. The address is null where nothing is cut: for solid glass, and for the App Grid on a plain
background (`appGrid.background`), which is a flat colour with no picture at all (`held_as` in `overlays.rs`). A picture is
asked for by name and number (`http://glass.localhost/bar?rev=7`). The newest picture of each name is kept, and the one
before it. A number that is not held gets nothing, and an address without a number gets the newest.

**Two copies of the wallpaper.** The core reads the wallpaper as Windows shows it on each display (`wallpaper.rs`),
laid out the way the desktop lays it out. From one opening of the file it makes up to two copies. The *soft* one is an
eighth of the display, blurred very hard and made a little more colourful: frosted glass shows it, the App Grid and All
Windows lie on it, and the text colour of the bar and the dock is judged on it, so that this never depends on the kind of
glass. The *clear* one is half the display, blurred by 3.2 pixels and also made a little more colourful: the liquid
kind bends what is behind it, so it needs the picture to be there. The clear copy is held only while the liquid kind is
chosen, and is let go of when frosted is chosen again. Between a change to liquid and the moment the clear copy
exists, a liquid picture is cut from the soft one. A liquid picture has at most 40,000 pixels, whatever the size of the
surface it is cut for (`MOST_LIQUID_PIXELS`): the graphics process of the web engine keeps a large reserve once it has been given
one large picture, and what is lost is not seen, because the copy is blurred before it is cut. The copies are made again only
when the picture, the way it lies on the display, or the display changes. A new size for the bar or the dock, or a new
strength, only cuts the pieces again, which costs almost nothing. Each display can have a picture of its own, so each has
its own copies; displays of the same size that show the same picture share them. Liquid pictures are written as PNG by a
small writer of the program, and frosted ones by Windows.

**The old glass stays until the new one is ready.** Reading a wallpaper for its copies is the slow part, and the look thread
does not spend that time once glass is up. A wallpaper that changes (a slideshow, a new picture every day) or a clear copy
that liquid glass newly needs is made on a thread of its own (`wowos-glass-copies`, in `make_apart`). The glass that is up
stays as it is. When the copies are ready, the thread calls the look thread back, which cuts and publishes. The bar and the
dock are never cut from a copy that is not the one for their kind, and what is shown goes from the glass of the old picture
to the glass of the new one, as it did when the look thread waited. The first glass of a run is made where it is asked for,
because nothing is shown before it. This is tested with a pretended wallpaper. It has not been watched on a real desktop
whose picture changes.

A picture may have been moved or deleted since it was chosen, and the pictures of Windows Spotlight are
deleted after a while by themselves. Windows goes on showing its own copy, and WowOS then reads that copy
too (`wallpaper::own_copy`). Which copy belongs to which picture is noted in the registry, in a form that is
not documented. Windows' copy is also read first when the picture is on a network place or is kept online only
(`wallpaper::read_from`): nothing is asked of the picture itself then, because the question could wait as long as
the network does, and reading the file would make Windows fetch it.

A picture that is there but cannot be read at that moment, such as one that is still being written, is read from
Windows' copy as well. If there is no copy to read, the glass has the colour that Windows has behind the wallpaper,
which is usually black. A picture that is there is then tried again, after 10 seconds and after that once a
minute (`Unread` in `glass.rs`), and the colour for the accent with it. A try that fails publishes nothing, and the log says once
that the picture cannot be read and once that it can again, without its path.

Using the wallpaper and not the live screen costs nothing while idle and never shows another
app's contents through the glass. The price is that a window sitting behind a surface does not
show through it.

**The limit that keeps text readable.** Glass is a tint laid over the picture: `finished = alpha * tint + (1 - alpha) *
picture`. A light tint over a bright picture would leave white text unreadable, so the picture is held too. Where the finished
glass would be lighter than the strength's `hold` (dark glass, with light text), or darker (light glass, with dark text), the
picture is brought to what the glass may reach, and its hue stays. The sum is in `glass_steps.rs`; the rounding goes
to the safe side of the limit, so no pixel ends beyond it. A pixel that is not beyond the limit is not touched, which is
why frosted glass at strengths that have no hold is byte for byte what it was before the liquid kind was added. The
stage in a browser does the same sums (`glass/limit.ts`), and `glass_limit_cases.json` (100 cases, written by
`ui/src/lib/glass/limit_cases.py`) holds the two programs to the same whole numbers. A page test
(`ui/src/app.glass-contrast.test.ts`) checks the contrast of the text with the glass, for every kind, scheme, strength and
surface, over the worst picture that the limit lets through: 4.5 to 1 for text, also on a row that is pressed, and 3 to 1 for
marks. One thing is weaker, and is held to what it always was: on dark frosted glass a word of the menu bar goes down to 3.7 to 1
while the pointer is on it, and to 3.2 to 1 while its menu is open, over the brightest picture there can be. Liquid glass has
fills of its own for these two (`--bar-hover` and `--bar-press` in `liquid.css`), which keep to 4.5.

**Something very bright behind dark glass.** Scaled down alone, a pale sun in an orange glow becomes a flat grey disc: it has
hardly any colour of its own, and the limit takes its brightness. So a pixel of dark glass that is above the limit takes its
colour from what lies around it, the more the brighter it is, and only as far as what lies around is bright itself: the sun
becomes one with its glow, and a white star on a black sky stays white. What is bright all over is made a little deeper, as a
pale colour that is only dimmed looks like grey; a white cloud stays without a colour. Then the pixel is brought to the limit
as before, so the contrast of the text is what it was. What lies around is worked out once for each copy of a wallpaper
(`glass_around.rs`): 40 means along its longer side, four bytes each, smoothed, in which a very bright pixel counts less.
They belong to the display and not to a piece of glass, so the bar and a panel under it agree where they meet. Light glass,
and glass without a hold, know nothing of this. The stage does the same sums (`glass/around.ts`), held by
`glass_around_cases.json`, which `ui/src/lib/glass/around_cases.py` writes. The small drawings in Settings, which dim their
picture as a whole, give it a little more colour as they do.

**The table of steps** is `crates/wowos-shell/src/glass_steps.json`, read by the core and by the pages
(`ui/src/lib/glass/steps.ts`) alike. It has the tint of each scheme for each of the three surfaces (`bar`, `shelf`, which
is the dock, and `panel`, which is everything that opens), and for each kind, scheme, surface and step (`clear`, `thin`,
`standard`, `dense`) the pair `[alpha, hold]`, where a `hold` of `null` means no limit. `solid` is not in it: it has no
tint and no picture. A new step is a new key in every one of those lines, and the tests of both languages fail by name
until the core, the stage and the pages agree.

A third key, `grid`, is for the App Grid over the whole display, which is held by the darkness that the person chose
(`appGrid.darkness`: `less`, `usual` or `more`) and not by a step of the glass. Each darkness has the strength of the overlay
at the top and at the bottom of the page, and a limit. The limit is `108` for `less` and `null` for the other two, so that
`usual` and `more` are drawn as the App Grid always was. The core cuts the picture under the panel tint at the strength of
the top, which is the lighter end, so that what holds there holds at the bottom too. The page draws the overlay itself, with
the same two numbers in its CSS, and a page test (`surfaces/grid/page.test.ts`) keeps the CSS equal to the table.

**The lens.** The page bends the picture of the liquid kind along its edge, with an SVG filter (`ui/src/lib/glass/lens.ts`,
the sums in `optics.ts`): a map says for each pixel how far inwards the picture is taken from there, and three displacements,
a little different in strength, give a fine colour fringe. There is **one lens for every size.** The map is made of nine
parts: the four corners are drawn once for a radius and a kind of edge, each of the four sides is one line of it that is
stretched, and the middle is flat. So a change of size only sets attributes of the filter. A corner is made for a radius of
64 pixels at most (`MAX_RADIUS`); a pill or a circle is cut by the clip of the surface. Lenses are kept for the next surface
of the same kind, in a small pool that empties itself when nothing has asked for a lens for a while. The kinds of edge are
`bar`, `pill`, `shelf`, `menu`, `panel` and `drop`. `pill` is the edge of one of the two pieces of a rounded menu bar (see
below): a piece is about 22 pixels high, so its edge reaches in less far than the lower edge of the whole bar does. Its
numbers were set by eye on the stage in a browser, not over real wallpapers. The core never bends anything: it sends the
clear picture and the pane, and the page does the rest.

**What is a sheet, a piece and a drop.** `Liquid.svelte` is the *sheet* behind the contents of a surface: the picture bent,
the tint, the light along the rim, and a lamp on the rim that follows the pointer (not on the bar, and with fewer animations
the light stays still). The dock is one sheet, and so is everything that opens: each panel, each menu, Search, the window
previews, Quick Preview and the App Switcher. The App Grid is a sheet too when it stands in a window in the middle (`appGrid.frame`): a panel
of glass, at most 1080 by 760 pixels, with the picture of the whole page behind it moved back to where the sheet lies
(`Grid.svelte`). Over the whole display it is no sheet, but the overlay of the table above. Of a menu bar of the full look
(`bar.look`) only the lower edge is an edge of glass: it is bent along its lowest 12 pixels, with light along that edge, and
the rest is the plain picture. A rounded bar is two boxes of glass instead, one at each end, each 3 pixels inside the top and
the bottom of the strip, with round ends (a radius of 12 pixels at most). The wallpaper shows in the gap between them, and
the buttons keep the whole height of the strip. Frosted glass in the pieces is the picture of the strip, fixed to the window,
so that it runs on unbroken behind the gap. In a Windows contrast theme the pieces are plain boxes with a line. The window
stays the whole strip, so a click in the gap belongs to the bar. That was tried in the program by a script. A tile, a key or
a field on a sheet is a thinner *piece* (`piece.ts`): a tint of its own and light on its rim. It bends nothing, because what
is behind it is the sheet, which is blurred already: a lens there changed no pixel by an amount that can be seen, and the web
engine kept graphics memory for each one long after the panel had closed. The knob of a slider becomes a *drop*
(`Drop.svelte`), which does bend what is under it, and only while it is held.

The dock's sheet, the *shelf*, has three shapes (`dock.shelf`, drawn by `Shelf.svelte`). `free` floats and is round on all
four corners. `edge` is joined to the edge of the screen and is round only on its two inner corners. Frosted glass then
reaches one pixel past the edge. The liquid sheet reaches 24 pixels past it (the depth of the lens's edge plus two), where
the window cuts it off, so that the lens has no edge to bend the picture along at the foot and there is no light there.
`none` draws no sheet at all: the icons stand on the wallpaper, a mark under an open app has one ring of its own, wider than
on a shelf (`BARE_MARK_RING`, in `marks.ts`), and so has the line between the groups of icons. A Windows contrast theme
draws a plain shelf there because the marks need a ground. The radius is at most half the height of the shelf, and the light
on the rim is cut for the room of a sheet that is as round as it is high (`rimOf`, in `rim.ts`). The core knows the shape only
for sizes: a shelf at the edge keeps no gap to the edge and no free space beyond it (`dock_metrics.rs`). A dock that is too
long for its display is drawn by the page with smaller icons than can be chosen, and the window and the strip keep the depth
that the chosen size asks for. The core cuts the same kind of glass strip for the three shapes, and the page does the rest.

**What is off in which case.** Nothing is bent, and no sheet is drawn, for frosted glass, for solid glass, where a surface
has no picture yet (it draws its solid colour), for a dock with no shelf, and for the App Grid on a plain background, and in
a Windows contrast theme, which gets no glass at all; the theme can be switched while the pages are open, and they follow.
With every surface solid the wallpaper is not read, unless the accent is to be taken from it. The clear copy is held only for
the liquid kind. `--report` has one `glass` line with the number of times the copies were made and the pieces cut, the kind,
the strengths and the sizes of the copies.

**The stage** in a browser cuts its glass the way the core does (`ui/src/lib/mock/glass.ts`): it draws a
wallpaper, makes the two copies from it (in sizes of its own) and holds the pieces under the same limit. The address can lay other pictures
behind the glass, to see it over the worst ones ([CONTRIBUTING](../CONTRIBUTING.md#work-on-the-interface-in-a-browser)).

### One accent for every page

The person chooses the accent once (`appearance.accent`: one of eight colours of the table, Windows' own, or the one of the
wallpaper). The core puts the colour in force into `state.appearance.accent`, and what Windows says
(`windowsAccent`) and what the wallpaper has (`wallpaperAccent`) stay beside it. The wallpaper's is the strongest hue of 24,
weighted by how colourful each pixel is, found in the small picture before it is blurred; where the picture has no clear
hue, it is Windows' own. A change of Windows' accent reaches the pages within the one-second look. A colour that suits one
scheme need not suit the other, so `ui/src/lib/settings/accent.ts` makes of it one colour for dark glass and one for light
glass: the colour is mixed with white (dark glass) or black (light glass), in fifty steps at most, until it stands out from the
solid panel of that scheme by 3 to 1, and the text on it is white or black, whichever reads at 4.5 to 1. A colour that is
fine already is not touched. `lib/taste.svelte.ts` writes the four results on the root element of every page
(`--accent-dark`, `--accent-fg-dark`, `--accent-light`, `--accent-fg-light`) before a surface is mounted and again whenever
the state changes, and `app.css` maps them to `--accent` and `--accent-fg` under the scheme of each surface. So menus,
Search, the Control Hub, switches, sliders and the Settings window follow one colour, with no restart. A Windows contrast
theme keeps Highlight.

## The painter

`crates/wowos-paint` draws WowOS's own wallpapers. It is arithmetic and nothing else: it has no dependencies, it
knows nothing of Windows and it reads and writes no file. It is given an `Order` (which design, which set of colours, light
or dark, which seed, a turn of the hues, and how large) and gives back the rows of the picture, three bytes a
pixel, blue first, as Windows' encoders take them. What happens to the pictures afterwards is the business of the program
that uses it, and the library does not know it.

**What it draws.** Eight designs (`Design`: `haze`, `ridges`, `silk`, `paper`, `ribbons`, `night`, `shallows`, `sands`), each
with two to four sets of colours (haze four) out of six words (`Palette`: `blue`, `green`, `rose`, `violet`, `graphite`,
`sand`), each set in a light and a dark version. *Haze* is wide veils of colour that lie over each other. *Ridges* is a
mountain range and hills before it in the mist of an early or a late hour. *Silk* is folded cloth in one colour, lit from the
side. *Cut Paper* (`paper`) is sheets of coloured paper with openings, one behind the other, each throwing a soft shadow on
those behind it. A set that a design does not have is drawn as its first. `designs()` says what there is to choose from, and
says for each design whether it is `offered`. Places are counted in units of the shorter side of the picture, from its
middle, so a design looks the same at every size, and a wider display sees more around the same middle.

*Ribbons* is bands of thin coloured glass that turn over themselves, *Clear Night* (`night`) a sky full of stars over dark
hills, *Shallows* a beach seen from high above with clear water running up the sand, and *Sands* dunes one behind another in
haze. All eight are offered. A new design can wait in the painter until it has been judged by eye on a sheet of pictures
(`WAITING` in `palettes.rs`): it is drawn, held by the same tests and keyed like the rest, but no page lists it. A developer
sees one that waits with `WOWOS_ALL_DESIGNS=1` in a debug build (a release build never reads it), or with `?designs=all` on
the stage. The stage has no painter. It shows small pictures that the painter drew, two seeds of each design, and turns their
colours itself for a hue.

**How it draws.** Colours are mixed in OKLab, where equal steps look equal, and layers are laid over each other in the
screen's own values, because that is how Windows lays pictures over each other. So a picture made of layers looks the same
whether it is painted in one piece or put together on the screen. A hue (`Order::hue`, whole degrees) turns every colour of
the set round the colour wheel of OKLab by that many degrees: lightness and strength stay, so a turn recolours a design and
does not lighten or darken it. A whole turn is no turn, and the order is put in one form (-180 to 179) before it is keyed.
What changes slowly in a design (the shape of a veil, the height of cloth) is worked out once on a coarse grid (`field.rs`,
96 points to a unit, and no more than 262,144 points) and read between its points, so that a pixel costs a few readings and
not a few hundred steps of arithmetic. A little noise, different from pixel to pixel and the same for the three colours of
one pixel, is added before the rounding to a whole number: without it the 256 steps of a soft gradient show as stripes.
`Picture::new` works out what the whole picture shares, and `Picture::rows` draws any rows of it, in any order, on any
thread, so nobody has to hold all of it. `Picture::paint` and `paint_with` do that on up to 64 threads (`MOST_THREADS`), and
hand the strips to a function of the caller in order, on the calling thread. At most two strips for each thread are alive at
a time. That function can say stop, and then the threads stop within one strip and are gone before `paint` returns. If a
thread panics, nobody waits for it for ever.

**What it guarantees.** The same order gives the same bytes, on any number of threads, in any strips, and on every computer.
That is why the painter has its own sine, cosine, powers, logarithms and cube roots in `maths.rs`: what the standard library
calls for them is the system's and differs between versions, whereas plain sums, products and roots do not. `Order::key` is a
number (FNV-1a over the painter's `VERSION`, the design, the set, light or dark, the seed, the hue and the size, after
everything that makes no difference to the picture has been put in one form, and then stirred once more) that is the same on every computer and that is
meant to become a file name. Raising `VERSION` changes every key. The sizes are cut to 8192 by 8192 (`MAX_SIDE`) and a size
of nothing is one pixel. What is held is checked by `crates/wowos-paint/tests/painter.rs`: the digests of every design, set
and mode (at one size and one seed) are written down, so a formula that changes anything fails there by name until its
numbers are written again; the keys are written down too; a hue turns the colours of every design, a whole turn changes
nothing and the lightness stays; the strips behind the bar and the dock are never in the gap of brightness in which the glass
keeps the text colour it had, over three shapes and five seeds; and the strips, the threads and a stopped or panicking
function are tried. What is not tried is "every computer": the same bytes have been compared only between two builds on one
computer. The example `examples/sheet.rs` draws sheets of pictures to look at, as PNG files in a folder it is given, and
measures how long drawing takes.

## The wallpaper

WowOS can draw the desktop picture itself, with [the painter](#the-painter), and put it on the desktop, or it can have
Windows show a folder of the person's own pictures. The person chooses on the page Wallpaper, and until then nothing is
changed: `wallpaper.source` is `windows`. This is the third thing of the person's that WowOS can change (see
[Ground rules](#ground-rules)), so it is built like the other two: what was there is recorded before it is touched, every call
that acts is behind the dry switch, and safe mode and a profile folder leave the desktop alone. The library half is
`wallpaper_change` (what each display shows and whose it is, the record, the calls that act). The program half is
`wallpapers.rs` (the worker, saving a copy, the small pictures of the page, the errand of the uninstaller).

**The settings** are `wallpaper.source` (`windows`, the usual one; `drawn`, a picture of WowOS's own; or `folder`, the
person's own pictures), `wallpaper.design` (a design of the painter, or `any`), `wallpaper.palette` (`blue`, `green`, `rose`,
`violet`, `graphite` or `sand`; a design that has not that set is drawn in its first), `wallpaper.scheme` (`theme`, the usual
one, which follows dark mode, `light` or `dark`), `wallpaper.seed` (a whole number from 1 to 1,000,000, which makes one
picture of a design and not another) and `wallpaper.hue` (a turn of the colours, from -180 to 180 degrees in steps of 10).
Two more are about when and where a picture is drawn: `wallpaper.change` (`never`, or `day`: another picture every day) and
`wallpaper.displays` (`same`, or `own`: another picture on each display). And three are for the folder: `wallpaper.every`
(`halfHour`, `hour` or `day`), `wallpaper.shuffle` (yes, the usual one) and `wallpaper.fit` (`fill` or `fit`). `any` is not a
design but a choice: the design is one of those that are offered, taken by the seed, so another seed is likely to be another
design, the same seed is the same one, and the set of colours stays the person's. `after_change` in `commands.rs` tells the
worker of any change to them, by whatever way it came (a click, a batch, a reset, Undo). A change of the source from `drawn`
or `folder` to `windows` is a putting back. A change that makes the source `drawn`, or is made while it is `drawn`, is a wish
for a picture. A change that makes the source `folder`, or changes `every`, `shuffle` or `fit` while it is `folder`, is a
wish for the slideshow. A click on the design that is chosen already changes no setting, so `set_setting` and
`change_settings` call `chosen_again`, which means something only while the page says `other` or `refused`: then it is a
choice like any other. The same is true of choosing the folder again (`folder_chosen`), which sets the slideshow anew while
the source is `folder`.

**What makes a picture another one.** The picture of a display is drawn for a seed that is worked out from the one the person
chose (`seed_of`). Where `wallpaper.change` is `day`, the seed is mixed with today's date, which is the date on the person's
own clock as one number (26 December 2026 is 20261226, from `GetLocalTime`), so that a day is the person's day and not
Greenwich's. Where `wallpaper.displays` is `own`, the seed of each display after the first is mixed with its place in the
list of displays. The mixing (`mix`) is a few multiplications and exclusive-ors of the kind that stir all bits, the same on
every computer, so that the same date and the same display give the same picture, whenever and as often as it is drawn. The
cards on the page have the seed the person chose, and so does every picture while `change` is `never` and `displays` is
`same`: nothing is mixed. The date is part of what a pass was drawn for (`Want`), so midnight makes the look thread see a
change by itself, and the picture of the new day is drawn after the usual pause of a change by itself. Previous One is off
while `change` is `day`, and the name of a saved copy then ends with the date. This has been tried only against `Pretend`
with a date that the test sets: nobody has watched the desktop change over a midnight.

**One worker, and the pauses.** Every call into Explorer that sets, starts or puts back a picture is made by one thread,
`wowos-wallpaper`, which exists only while there is something to do. (The look thread reads the wallpaper for the glass by
itself; see [Glass](#glass).) Nobody waits for it: the commands (which run on the main thread),
the look thread and the page's questions each write a wish into a small table under a lock, with the time it is due, and make
sure that a worker is there. A wish is one of four kinds: a look at what the displays show (for the page), a change by itself
(dark mode, a display, the seed, the turn of the colours or, while a new picture comes every day, the date has moved: the
look thread compares them once a second with what the last picture was drawn for), a person's choice, and a putting back. The
table holds one wish. A choice or a putting back replaces any wish and stops the pass that is under way at its next step, and
the newest of them wins; a look, or a change by itself, replaces nothing of its own kind or above. The worker looks at the
table every 40 milliseconds, does the wish when it is due, and goes when there is none. It gives its place in the set of
`slots.rs` back under the same lock that says it is gone, so that a wish that comes in that moment starts another worker and
is not left for ever. A worker that Explorer has held for three minutes is given up: the next wish starts another, the old
one does nothing more when it wakes, and the page is told `refused`. The pauses are these. A choice waits 0.4 seconds, so
that twenty quick clicks make one picture: only the newest is drawn. A change by itself waits 2 seconds after it was seen to
be due, because Windows works on after a change of theme (it turns dark mode and puts up a picture of its own), and does not
wait when WowOS itself has just switched dark mode (`switched`, remembered for 10 seconds). While a program fills the display
(a game, a full-screen video, a presentation) or energy saver is on, a change by itself tries again after 30 seconds; a click
never waits for that. After a pass that failed nothing is tried by itself for 60 seconds. The page's look is asked for again
when what it was told is more than 20 seconds old. After a call to set a picture, Explorer is asked every tenth of a second,
for up to 8 seconds, whether it names the file now. An empty answer is doubted for up to 2 seconds, unless Windows says that
the background is a plain colour. The worker's thread runs at a lower priority than normal, and so do the threads that draw.

What starts a worker is a wish and nothing else: a change to the wallpaper settings (`asked`, from `after_change`), a click
on the design that is chosen already, a folder that is chosen (`folder_chosen`), Another One (a change of the seed), the
button Put Back (a change of the source to `windows`, or a putting back at once when the source is that already), the look
thread's once-a-second comparison (only while the source is `drawn`), and a question of the page that finds its look stale.
What stops one is that there is no wish left, that safe mode or a profile folder is in force (nothing is asked of Explorer
then), the end of the program (`stop`, which gives the pass a moment), or the three minutes above. While the source is
`windows` nothing is compared at all. While it is `folder` the look thread asks for nothing by itself except one thing: a
choice that found no display to set is tried again, after the usual pause of a choice.

**The order of a change** (`Engine::draw`) is: look, draw, look again, record, set, note. First each of the program's displays
is asked what it shows and whose that is. Then the picture for each display that is to change is drawn, one of exactly its
pixels, into a file named by the key of its order, written beside and renamed, so that a picture that is there is never drawn
twice; a change that cannot be drawn changes nothing. Then the displays are looked at once more, because drawing takes seconds
and a theme or the person may have put up another picture meanwhile; what is changed and what is left alone is decided from
this second look. Then, for each display that shows something that is not ours, a copy of what it shows is made into the
folder `before` and flushed, and the record is written, flushed and renamed: no copy means no record, and no record means
nothing is changed. Then each display is set in turn. A change by itself asks Explorer once more, right before, whether the
display still shows ours. The call lays the picture out as `fill` (how pictures lie is one setting for all displays, and goes
back to what it was if the picture is not taken), and the worker waits until Explorer names the file. At once after each
display, and before anything may stop the pass (a newer click, the end of the program, a power cut), the record notes the
picture and is written again: a picture of ours that is up and not in the record would be taken for the person's own by
whoever looks next, and what was there before would be replaced by it. Last, what was made is noted (the last eight pictures,
for Previous One), the other of light and dark is drawn so that dark mode can be switched at once (while the scheme follows
dark mode), the pictures that are not needed are tidied away, and the page is told. A display that already shows the very
picture that is wanted is not set again, since each setting makes Windows keep another copy of it. A test cuts the power at
each of these steps (`Step`) and checks that the old picture can still be put back.

**Whose picture a display shows** (`Shows`) is one of five, and decides what may be touched. *Ours* is a file named as ours
(sixteen hexadecimal digits of a key, and `png` or `jpg`) in the folder `wallpapers` itself. A *moved copy of ours* is what a
program that protects an OLED screen leaves, which moves the picture a few pixels and puts up a copy under a name of its own:
the display counts as ours when that copy, or Windows' own copy of it when the file cannot be read, looks like the picture
last put on that display (both shrunk to 32 by 20 pixels, the mean difference under 8 of 255). *The person's* is anything
else, and *a plain colour* is no picture at all. The fifth is *the slideshow that WowOS set* (`Show`): the pictures in it are
the person's own, and the file that Explorer names is whichever of them is up this moment, so the display counts as ours when
the record says that WowOS set a slideshow (`Record.show`) and Windows names the same items in it now (`show_is_ours`), and
does not say that the background is anything but a slideshow. A slideshow is one for all displays, so when it is ours every
display is. What the person does to it in Windows (how often, whether it is shuffled) does not make it theirs; another folder
does, and so does any picture that is put on a display. A picture shown from Pictures\WowOS is the person's, however much it
looks like the one of ours that was up, because the person has put it there. A change by itself touches only displays that
show ours or a moved copy of ours; a choice takes every display, after recording what it shows. When no display shows ours,
the person's own pictures stay, and the page is told `other`.

**A folder of the person's pictures** (`show_folder`) is a smaller pass than a drawn picture, because Windows runs the
slideshow and WowOS draws nothing and never moves, changes or deletes one of the pictures. It is a choice only: it happens
when the person chooses the folder, or the source, or one of `every`, `shuffle` and `fit`, and never by itself (not at a
start, not when a display comes or goes, not when dark mode changes). From `drawn` to `folder` there is no putting back in
between, so the record keeps what was there first. The pass looks at the folder before anything else. If it is not there, or
no longer a folder, the page is told `gone`; if it holds no picture that a slideshow shows (the endings `jpg`, `jpeg`, `jpe`,
`jfif`, `png`, `bmp`, `dib`, `gif`, `tif`, `tiff`, `webp` and `wdp`, looked for in the folders inside it, three deep, without
following a link to a folder; where more than 4,000 folders would be gone into, or more than 50,000 entries of any kind
looked at, the looking stops and it counts as holding one, because Windows then shows what there is) it is told `empty`. In
both cases nothing is changed and the pass fails with `wallpaper:gone` or `wallpaper:empty-folder`. Otherwise what each
display shows that is not ours is recorded with its copy, as before a drawn picture, and the record is written with `show`
(the folder, whether shuffled, and the milliseconds a picture stays) *before* the call that sets the slideshow. The order is
the point: a slideshow of the person's own pictures is otherwise taken at the next look for the person's own choice, and what
was there before would be overwritten by one of their pictures. Then Windows is given the folder, the shuffle and the time,
for all displays together, and the way pictures lie (`fill` or `fit`), and the worker waits until Explorer names the same
items. A call that fails takes `show` out of the record again, unless Explorer shows the slideshow all the same. The record
is also the way back: Put Back, from the button or from a change of the source to `windows`, treats every display as ours
while the slideshow is up, and takes `show` out of the record once it is not up any more.

**What is kept.** What WowOS keeps for the wallpaper is in `%LOCALAPPDATA%\WowOS` (in the profile's folder under
`WOWOS_PROFILE`). The copies that the person saves are in Pictures\WowOS.

| What | Where |
|---|---|
| The record | `wallpaper.json`, version 1. What was there before: the kind of background, how pictures lay, the colour behind them, the slideshow, and for each display its id, its place, the file that Explorer named with that file's size and time, and the name of the copy. Also the file put on each display last, the names of the last eight files put up, and the last eight pictures made (design, set, seed, hue). And, while one is up, the slideshow that WowOS set from the person's folder (`show`: the folder, whether shuffled, how long a picture stays). A record without `show` is read as one with none, and the version is still 1. Written beside, flushed, then renamed. It names paths of the person's (the file that was on their desktop, the items of a slideshow that was, the folder of one that WowOS set), and nothing of it is sent to a page |
| The folder of pictures | `wallpaper-pictures.json`, version 1: the folder that the person chose for the source `folder`, as a path. A file of its own, because the worker writes the record in steps. In a dry run it is kept in memory only. It is read the first time it is needed, and a path that is not an absolute path of the plain kind (`check_path`, as for the folders kept in the dock) is not taken |
| Our pictures | `wallpapers\`, named by sixteen hexadecimal digits of the key and `.png`, or `.jpg` above 16 million pixels (JPEG at .97 with full colour) |
| Copies of what was there | `wallpapers\before\`. Also here, when a display that had a plain colour is put back while another shows a picture: a small picture of that colour, `plain-rrggbb.bmp` |
| Copies that no record speaks of | `wallpapers\before (kept)\` |
| A copy being written for the person | `wallpapers\saving\`, until it is moved to Pictures\WowOS |

A record of a later version of WowOS is never read or written over, nothing is changed while it is there, and the page is told
`refused`. A record that is there and cannot be read now (another program holds it) is left alone and nothing is changed. A
damaged one is put aside whole, as `wallpaper.json.unreadable` (and a number), and the next change begins a new record. When
there is no record, or a damaged one has been put aside, the folder `before` stays where it is, because a display may show a
picture from it. Its copies were made for a record that is gone, and one of them may be the only one left of the picture that
the person had, so the tidying after that change takes them into `before (kept)` (see below), but for what a display shows.
Nothing of ours deletes what is in `before (kept)`: the errand of the uninstaller saves it into Pictures.

**The tidying** takes only files named as ours, in `wallpapers` itself and not in the folders inside it, and the halves of files
that were being written. What the record or the last eight put-ups name stays (another virtual desktop may still show one), and
so does what Explorer names for any display at that moment, because a desktop that names a file that is gone shows nothing after
the next start of Windows. A file that cannot be deleted because it is in use is left. The copies in `before` (`tidy_copies`)
are tidied by other rules: one that the record names, or that a display shows, stays. A half-written one, and a small picture of
a plain colour that no display shows, are nobody's and are deleted. A copy that a record named until now is deleted only when
the picture that it was made of still lies where it lay, unchanged (size and time). Any other may be the only copy left of a
picture of the person's, so it goes into `before (kept)`, one by one, and the same picture only once, however often it comes.
When Explorer does not answer, or lists no display, nothing is tidied that time. A full disk is helped by tidying and one more
try.

**Putting back** (`give_back`) happens when `wallpaper.source` goes from `drawn` or `folder` to `windows`, however that
comes, and for the button (`restore_button` in `wallpapers.rs`: while the source is one of those two, the button makes that
change of the source, and is refused as `wallpaper:safe` where safe mode or a profile folder is in force; with the source at
`windows` already it is the worker's own putting back); never at a start and never on quit. It acts only on
displays that show ours at that moment, and a slideshow of the person's folder that WowOS set counts for all of them. Ending
that slideshow is part of it: what was there before comes back in its place, and `show` leaves the record. A display with the
person's own picture on it keeps it, and what the record held for it is let go. A display that is not attached is still owed
its picture, and what is kept for it stays. A display that has another id since (a device path changes with a port, a dock, a
driver or a switch between two graphics cards) is taken for the one that was there when they lie in the same place with the
same size, or when there is one of each; anything else would be a guess, so nothing is set and the page is told `refused`. A
picture is taken from the original when it is there and is the one that was seen (size and time), else from the copy, else
from the original even if it has changed. What Explorer did not say (how pictures lay, the colour behind) is not put back.
Windows has one switch for a slideshow and one for a plain colour, for all displays together, so these two are put back with
care. A slideshow comes back only when every display shows ours; otherwise each display gets the picture that it showed. A
display that had a plain colour gets Windows' switch that leaves the pictures out when every display is to be plain. When
another display shows a picture, it gets a small picture of its colour instead, and the person's picture on the other display
is not taken away. When the old background was Windows Spotlight, what comes back is the one picture it showed, and the page
is told `spotlight`: WowOS never calls the switch that turns Spotlight on, because Windows does not let a program do that, so
the person does it in Windows' own Settings. What did not come back stays in the record for another try, and the page is told
`refused` while the settings leave the wallpaper to Windows.

**The errand** `wowos.exe --restore-wallpaper` is the uninstaller's: a process of its own, with no window, which puts back from
the record and then saves into Pictures\WowOS every copy that may be the only one left (those in `before` and in
`before (kept)`, but for a copy whose original still lies where it lay; a small picture of a plain colour is only saved for a
display that shows it), as `Wallpaper from before` and the ending of the copy (and a number if the name is taken), unless the
same bytes are there already; a display that shows such a copy from our folder is set to show the saved one, so that the folder
can be deleted next. Its exit code says whether what WowOS keeps is still needed. **0**: nothing was owed, or it was put back,
and nobody's picture is left only with us. **1**: it could not be done now (Explorer does not answer, the record cannot be read
or is of a later version, a disk is full, no display was listed, or some display could not be put back and nothing had to be
saved into Pictures): everything is kept. **2**: a picture that was left only with us is now in Pictures\WowOS (one that a
display shows since it was put back from our copy, one for a display that is not attached, or one that was kept from an earlier
time). With 2 nothing of the person's is lost, so the data can go. The errand has no safe mode of its own: with a profile
folder, or with a dry run, it leaves the desktop alone and ends with 0. How the uninstaller uses the three codes is in
[INSTALLER.md](INSTALLER.md).

**What the page is told** is `WallpaperInfo` (`wallpaper_info`, and the event `wallpaper://changed`, which carries all of
it): the designs that are offered and their sets of colours as five colours each, for light and for dark; the displays, each
with its size and whether it shows ours; the `state`; the name of the folder of pictures, if one was chosen (`folder`: its
last part and never its place); why the last change of it was refused (`problem`: `gone`, `empty`, or nothing); whether there
is something to put back (`canRestore`); whether the background before was Windows Spotlight (`spotlight`); the last eight
pictures; a copy that is being saved (its size, how far it is); and the name of the copy that was saved last. The states are
`idle`; `drawing` (a wish that is more than a look, or a pass that is); `other` (WowOS is to draw, and the person's own
picture stays); `refused` (the last change was refused or failed: no record could be made, a disk is full, Windows did not
take the file, the record is of a later version) and `safe` (safe mode or a profile folder: nothing is set, and saving a copy
still works). While the settings leave the wallpaper to Windows, `refused` means that a putting back did not work on every
display, or that nothing is kept and ours may still be up, and the page turns it into two statements of its own
(`statementOf` in `lib/wallpaper.ts`). **No path ever goes to a page**: the copy that was saved is told by its name, and the
folder of pictures by the last part of its path; a test (`what_the_page_is_told_has_the_names_of_the_interface_and_no_path`)
holds the whole shape. The small pictures come by an address of their own,
`http://paint.localhost/<design>/<set>/<light|dark>/<seed>` with `w`, `h` and `hue` in the query, and `/now/<number>` for
what display number so-and-so shows while it shows ours (`SCHEME` and `WINDOW` in `wallpapers.rs`, and the policy in
`tauri.conf.json`). Only the Settings window is served. They are drawn one at a time on a thread of their own, the newest
asked for first, at most 200 waiting, and that thread never asks Windows, so that an Explorer that hangs cannot hold up the
pictures of the designs. What a display shows now is answered from what the worker saw at its last look. The pictures of a
design are the same each time and may be kept for ten minutes; the others may not.

**Saving a copy** (`save_wallpaper`) draws the chosen design at this display's size or at 4K, 5K, 6K or 8K (turned to stand
upright for a display that does), strip by strip so that a picture of 8K is never held whole, into `wallpapers\saving\`, and
then moves it into Pictures\WowOS (under a profile folder, into `Pictures\WowOS` inside it). It is a PNG when it has no more
pixels than 4K, and a JPEG above, named like `Haze blue dark 3840x2160 seed 1.png` (with ` hue 40` after the seed when the
colours are turned, and ` day 20261226` after that while a new picture comes every day; the design is the one that `any`
took). A file that is there is never written over: the new one is `(2)` and so on (`MoveFileExW` without the flag that
replaces). The progress goes to the page a few times a second, the copy can be stopped, only one is saved at a time (a second
is refused as `busy`), and it works in safe mode. Show in Folder shows the last copy in File Explorer.

**What stands between the program and the desktop.** Three things keep a test or a trial from changing it: safe mode refuses,
a profile folder skips, and `WOWOS_DRY` only says what would have been done. A pretend display (one from
`WOWOS_DISPLAYS_FILE`) is never set. While safe mode or a profile folder is in force nothing is read either: no record, no
Explorer. A development build with `WOWOS_MAY_SET_WALLPAPER=1` opens those two and nothing else (`WOWOS_DRY` still wins), and
a release build never reads the variable. The five calls that act (`set_picture`, `set_folder_show`, `put_back`, `save_copy`
and `show_in_folder`, written with the module in front) are named in the dry-switch test in `commands.rs`, which reads every
source file and fails when one is called bare, or without `dry::would` before it in the same function. Explorer is reached
through one trait, `Desktop`: in the program it is `IDesktopWallpaper` (`Explorer`), and in the tests it is `Pretend`, a
desktop that exists only in memory. `Pretend` is part of the library and not of its tests, so that the program's tests use
the same one. It can lag after a call as Windows does, refuse, ignore a call, list no display, or hang.

**What has been seen.** One real try, on 25 December 2026, for ten minutes, on one computer with one display and a picture as
the background. A design was on the desktop two and a half seconds after the click; Windows kept it as a PNG. A program that
protects an OLED screen moved it twice, and the worker knew the moved copy as ours. The change from light to dark reached the
desktop in under two seconds. Put Back brought the person's picture back, with its position and colour. Not tried on a real
desktop: a plain colour, a slideshow, Spotlight, several displays and the uninstaller's errand. Those are held by tests
against `Pretend`. Since then the designs of the painter have been drawn in the program, and a folder of pictures has been
chosen and shown in it, both as a dry run, which does not touch the desktop. Nobody has seen, on a real desktop, a slideshow
that WowOS set from a folder (how Explorer names its items, and how it keeps them after a restart), a picture that is new
every day over a midnight, or a picture of its own on each of several displays; the tests against `Pretend` hold those. Two
tests ask the real Windows and are ignored unless asked for; neither has been run: `the_real_desktop_is_only_read`, which
changes nothing, and `the_real_desktop_takes_a_picture_and_gives_the_old_one_back`, which does nothing unless
`WOWOS_MAY_SET_WALLPAPER=1` is set. What is not solved: with several virtual desktops a new picture reaches only the one in
front; and a picture that the person saved somewhere other than Pictures\WowOS and puts up may still be taken for a moved
copy of ours, when it looks like the picture last put on that display. A stricter comparison could take a moved copy of ours
for the person's own, and so lose the way back, so it is left as it is.

**Where the tests are.** The library: `wallpaper_change.rs`, against `Pretend`. The worker: `wallpapers.rs`, against
`Pretend` with short pauses, with a power cut at each step, with two displays, with an Explorer that hangs and with a record
of a later version. The same file holds the folder pass (a folder that becomes a slideshow after the record; a folder that is
empty or gone; a slideshow that Windows does not take; leaving the folder for Windows; a slideshow of the person's that was
there before), and the seeds (the picture of a day, which changes after a midnight that the test sets; a picture of its own
on each display; the numbers that a day, a display and `any` make of the seed, written down so that they are the same on
every computer). The errand: `wallpapers.rs`, which also holds the texts of the uninstaller to the program's spelling. The
dry switch: `commands.rs`. The page: see [The Settings window](#the-settings-window).

## State and messages

The core owns the truth. The interface draws it and sends requests.

- **State down.** The core keeps one object: the displays, the app in front, the dock's items,
  system status, glass, appearance, settings. A surface asks for all of it once (`get_state`) and
  then receives `shell://state` events carrying only the top-level parts that changed, in the
  order they changed. A page that reloads recovers by itself.
- **Requests up.** The interface calls commands such as `activate_app`, `open_panel`,
  `set_volume`, `set_setting`. A setting is changed by its dotted name (`dock.size`) and comes
  back as a state change like any other ([how a change is judged](#settings)). A command answers "yes, taken", not "done": what it did
  arrives as state.
- **Commands for one window.** Some commands refuse every window but the one they are for, by its label. For the App Grid and
  Settings, `grid_hide` hides an app from the App Grid or brings it back (it answers `not an app` or `too many`, and
  `apps://changed` tells the pages); for the App Grid alone, `grid_at` says which app is first in view as the grid is put
  away, so that it opens there again (kept in memory only). For Search, `peek_file` asks what its pane shows for a file,
  named by the number of the set of results and the row and never by a path (it answers `stale`, `off`, `gone` or `failed`),
  and `note_used` says which result was chosen, for what Search learns (it is ignored while learning is off). For Settings,
  `forget_used`, `save_settings_file`, `load_settings_file` and `choose_pictures`: the last three open Windows' own file
  window, and are described under [Settings](#settings). Beside these, `panel_page` is tied to no window: it is the Control
  Hub saying that its tab has turned it to Today or back. Whoever opened the panel is told by `panel://page` (`token` and
  `page`), so that the menu bar lights the button of the page that shows.
- **What a show message carries.** The messages that make a surface draw (`surface://show` and the like) have the pane and
  the address of the picture (null where there is none). The App Grid's and Search's have also the strip that the dock takes on
  that display (`dock`, in CSS pixels from the corner of the window, or none), because both may have to end above it
  (`above_the_dock` in `overlays.rs`): the grid leaves the strip free, and the list of Search, where the dock is along the
  bottom, shows only the rows that fit above it. The App Grid's has also the app that was first in view (`at`); Search's has
  what it has learned (`used`, or nothing while learning is off).
- **One bridge.** Interface code talks only to `ui/src/lib/bridge`. Inside the program that is
  Tauri. In a browser it is the stand-in core, with the same commands and events.

Two parts of the state that are easy to get wrong:

- `appearance.region` is the regional format Windows is set to, which is not the display
  language: a language tag, the first day of the week and whether the clock is 24-hour. Dates,
  times and numbers follow it.
- A slider sends many values while it moves. Each side keeps only the newest, and the slider goes
  on showing what the person chose until the core reports the same. The display is never dimmed
  below 5 percent.

## Settings

A setting has a dotted name (`dock.size`, `appearance.accent`) and is held in the core as one typed structure
(`model::Settings`). The pages are told it as state and change it with commands. The file it is kept in is
described under [Data on disk](#data-on-disk).

**One table says what the settings are.** `crates/wowos-shell/src/settings_table.json` has a line for each setting (97 of
them): its name, its kind (`type` in the file), its usual value, its words or its range, whether a reset puts it back,
whether a loaded settings file brings it, and, for the accent, the colour of each word that is one. The kinds are `yes` (true
or false), `whole` (a whole number from `min` to `max`), `number`, `word` (one of `words`), `list` (some of `words`, each
once, in the person's order, and it may be empty), `chord` (a key chord, or none), `pins` (the apps pinned to the dock),
`clock` (true, false, or none for "as Windows has it") and `text` (at most `max` characters, judged by a rule of its own;
only the address of the person's own web search is one). Three more fields refine a number. `step` keeps it at a multiple of
that number, counted from zero, and takes the nearest value, a half going away from zero, in the core and in the pages alike
(the spacing and the reach of the dock's magnifying, and the turn of the wallpaper's colours). `zero` makes 0 a value as
well, besides `min` to `max`, meaning "as many as fit" (the columns and the rows of the App Grid). `carry` and `reset` are
said below. The core takes the file into the program (`settings::table`), the pages import it (`lib/settings/table.ts`) and
the stand-in core is made from it (`lib/mock/settings.ts`), so the words, ranges and usual values are written once. Tests in
both languages hold the table to the types: every setting has a line and every line a setting with the same usual value, the
words of the table are the words of the types, a word that is not one is refused for each setting that has words, and the
stand-in refuses with the very sentences that the core does. A setting added to the types without a line in the table, or a
line without a setting, makes tests fail by name. The dock's pins, what starts at sign-in, the hiding of the taskbar and the
switch that lets Search learn (`search.learn`) are marked so that a reset leaves them alone, and a test holds that list to
those four. A loaded settings file leaves out the same four, the address of the person's own web search and every setting of
the wallpaper (`carry` is false for them, 16 in all). They are the dock's apps, the two that act on Windows, the place to
which every web search goes, the switch for learning, and the picture on the desktop, which is this computer's: a file that
was made elsewhere must not change it. A style does change the wallpaper, with a tick of its own.

**A change is judged on a copy before it is made.** `set_setting` takes a name and a value. The name must be a setting and
the value one that it takes, and a shortcut that cannot be taken from every program is refused with the chord as it was sent.
The pins change only through `pin_app`, so a change that would alter them is refused, judged on the result and not on how the
name was spelled. The start at sign-in is changed by `set_setting` alone, after Windows' own list has been changed, and never
as one of several. Only then is the change made, on the settings as they are at that moment, and tidied (`settings::sanitize`
keeps every value inside the range that the interface can draw). The address of the person's own web search
(`search.webAddress`) has a rule of its own, which the core and the stage's stand-in judge by the same cases
(`web_address_cases.json`): nothing, or at most 500 characters of an `https://` address with no space or control character, a
host with a dot and only letters, digits and hyphens (a last name that is a number, in digits or in hexadecimal as `0x1f`, is
refused unless the host is a right IPv4 address: four numbers up to 255, none with a leading zero), a port from 1 to 65535
if any, no user name, `%s` once and after the host, and any other `%` only as the start of a two-digit escape. A text that
does not fit is refused as `web-address`. The source of the wallpaper cannot be set to `folder` until a
folder of pictures has been chosen (`wallpaper:no-folder`), by `set_setting` and `change_settings` alike. `change_settings`
takes 1 to 64 changes: they are tried in order on one copy, the first that is refused is the answer, and either all are made
or none, as one message to the pages and one write. It also takes the word `undo`, which can only be `style` (see the next
paragraph).

**Undo takes back a reset, a style or a loaded file.** `reset_settings` takes 1 to 256 names of the table and puts each at
its usual value. A name that is not in the table, or is marked so that a reset leaves it alone, refuses the whole reset. What
each setting was and what it was made is kept in a journal (`journal.rs`), of which there is one, and which says what made
the change: `reset`, `style` or `file`. A style is a ready-made set of settings that a page writes with one `change_settings`
that says `undo: 'style'` (21 settings of the glass, the accent, the text, the menu bar, the Control Hub and the dock, and
five more of the wallpaper if the person ticked so; never the dock's place or pins, the keys, anything about the network, the
web address or sign-in; the list is `lib/settings/styles.ts`). Styles that are tried one after the other count as one: the
journal keeps the first earlier value of each setting, so one Undo goes back to before the first, and a setting that is back
at what it was has nothing to take back. A settings file that is loaded (see below) is kept in the journal as `file`.
A reset, a loaded file, or a style that does not follow another style replaces the journal if it changes something, and leaves
it as it was if it changes nothing. A change by hand does not touch it. The journal never holds a setting that a reset leaves
alone. `undo_settings` puts back each setting that still has the value the journal gave it. A setting that was changed by
hand since stays as it is, and the journal is used up. The journal is kept beside the settings in the file, so that Undo is
there also after a restart. The pages are not told it with the settings: `get_info` says what can be taken back (`undo`:
what, and the names, or none), and the message `info://changed` says when that is different.

**A settings file** takes the settings to another computer, or back after a fresh install. `save_settings_file`,
`load_settings_file` and `choose_pictures` are for the Settings window alone and answer any other with `settings only`. Each
has the person choose in Windows' own file window, which `ask` in `settings_file.rs` is the only function to show. The core
gets the path from that window and tells the page only what came of it (`did`: `saved`, `loaded` with how many settings came
and how many were left, `chosen` or `cancelled`), never a path. `choose_pictures` has the person choose a folder of pictures
instead: the core keeps it, switches the source of the wallpaper to `folder` and sets the slideshow from it (see
[The wallpaper](#the-wallpaper)). The settings file is `{"wowos":"settings","version":1,"settings":{...}}` and holds every setting
of the table whose `carry` is not false, and nothing else: no path is in it, because no setting holds one, and it has none of
the arrangement of the App Grid, the folders kept in the dock, the hidden apps or the journal. A group of which nothing
travels, the wallpaper's, is left out and not written empty. It is written to a new file beside its place and then put in its
place, so that a cut leaves the old file whole, and into the file itself where nothing can be written beside it (or where
the place is a link). No more than 4 MiB and one byte of a file are read, whatever its size, and a longer one is refused
(`file:too-large`). It is taken only if it is JSON that says it is `settings` of WowOS (`file:not-ours`) of version 1 or
earlier (`file:newer`), and with a `settings` object. Its names are then taken in the order of the table, each through the
same refusals as `set_setting`, on a copy: a value that is refused, a name that does not travel and a name that no setting
has are left, and the rest comes. The pins can never change by it. A loaded file is a change like any other, so
`after_change` follows it, and the journal keeps it as `file`, so that one Undo takes it back. A dry run shows no window and
answers `cancelled`. A development build can answer the window itself with `WOWOS_CHOOSE=<path>`, also in a dry run, and a
release build never reads it; writing the file at the path that was chosen is not behind the dry switch, because the person
has just chosen it. A settings file has been saved, loaded and undone in the program by a script; nobody has done it by
hand.

**What the core keeps beside the settings, and not in the table.** Four things are kept in the same file but are not among
the settings (`Beside`, in `model.rs`): the order of the App Grid (`grid`), the folders kept in the dock (`folders`), the
apps hidden from the App Grid (`gridHidden`) and the journal of Undo (`undo`). No change of a setting touches them, and a
read or a write of the file moves all four together. The folder of pictures of the wallpaper, what Search has learned and the
record of the wallpaper are in files of their own (see [Data on disk](#data-on-disk)).

**What follows a change** is done in one place, `after_change` in `commands.rs`, which every command that changes settings
ends in, so that none can forget a part. It compares the settings as they were just before the change and just after it.
Turning off the finding of files makes the core let go of its list of what was found. Turning off learning deletes the file
of what Search learned, with `used.json.tmp`, on a thread of its own (`wowos-forget-used`); a forget waits for a use that is
being kept, so that the use is not written back after it. A different journal is told to the pages. Any change to
a `wallpaper.*` setting is told to the worker of the wallpapers, which draws, sets the slideshow or puts back (see
[The wallpaper](#the-wallpaper)). Whatever the change was, the look thread is woken, which lays the surfaces out and cuts the
glass again, and the desk thread compares the room it keeps free with what the settings now say. The pages hear of the new
settings as state, like any other change, and the saver writes the file.

## Taking the taskbar's place

This is what a plain start of a release build does, since version 0.3.2: people who start a dock expect
one bar at the foot of the screen, not two. It has been run for real on one machine, a few times and
briefly, and gave everything back each time: on quitting, and after being ended by force, once with its whole process
tree. The logo menu's line was run there in an earlier form, which wrote the setting. It has not yet been through a restart of Explorer or a sign-out with the taskbar hidden. With `--beside` the
taskbar stays, unless the person keeps it away (`general.inPlace`) after trying that for 20 seconds; this way,
with its trial and with Keep, has only been tested without a desktop.

Three modes:

| Mode | Taskbar | Screen space | Shortcuts | Windows key |
|---|---|---|---|---|
| `--safe` (default for development builds; forced by `WOWOS_SAFE=1`) | untouched | untouched | no | no |
| `--beside` | untouched, unless kept away or tried in Settings | reserved for bar and dock | yes | opens Search while the taskbar is away |
| `--full` (default for release builds) | hidden, unless `general.hideTaskbar` is off | reserved for bar and dock | yes | opens Search while the taskbar is away |

A release build under `WOWOS_PROFILE`, which only a test uses, starts beside the taskbar: a word that somebody
forgets must not take the taskbar of the person at that computer. Safe mode also leaves the list of programs that start at sign-in alone. In every mode a taskbar
that an earlier run left hidden is put back at the start.

Everything here is owned by the `wowos-desk` thread. It has one job, `sync`: compare what the
settings ask for with what is in place, and close the gap. It runs at start, once a second while
the taskbar is hidden, and whenever Windows reports a change.

The switch in Settings (`general.hideTaskbar`) decides for good. A line in the logo menu, which Search offers too,
brings the taskbar back **for now** (`show-taskbar` in `commands::act`, `Desk::for_now`), for whatever is only there, such
as the icons of the notification area. No setting changes by that and nothing writes it down: whoever forgets to hide
it again must not find two bars at the next start. The same line then reads Hide Windows Taskbar (`hide-taskbar`),
which also switches the setting on where it was off, and a change of the switch ends the look for now as well. Meanwhile
`get_info` says `for-now` of the taskbar, and Settings says it in words under the switch, which stays on. Where hiding
asks a question first (`--beside`) or was refused, the line opens the row in Settings. The rule for all of this is one
function for the menu and for Search (`ui/src/lib/taskbar.ts`).

### Hiding

Two things hide the taskbar, and both are needed. Windows' own "automatically hide the taskbar"
setting gives its strip of the screen back to other windows. Making each taskbar window fully
transparent and deaf to the pointer stops it sliding into view over the dock. The taskbar is
never destroyed, moved or resized.

Nothing is hidden before the bar and the dock are on screen (see [Starting](#starting)). Then, in
order, stopping at the first failure (of step 4 a failure is only logged, because the other ways back remain):

1. Start the guard and wait until it is watching.
2. Check that the taskbar exists and is at the bottom of the screen. If it is elsewhere, leave it
   alone and say so in Settings, until Windows says that something has changed and it is at the bottom. If there is
   none, wait for half a minute, by the clock: at sign-in WowOS may be there before Explorer has made it. For the
   same half minute a guard that did not come in time is looked for, and no other is started.
3. Write a record of how things were to `%LOCALAPPDATA%\WowOS\taskbar-hidden.json` and flush it
   to disk. What an existing record says about the taskbar is kept, because after a crash the present
   state is not the original one; only the process it names becomes this one.
4. Add an entry that makes Windows run `wowos.exe --restore-taskbar --orphaned` at the next sign-in.
5. Switch auto-hide on if it was off, and check that Windows took it.
6. Make every taskbar window transparent, and check.

A taskbar that was left alone for a reason is not tried at every look. Switching the wish on earns it a try at once,
and a change of any other setting does so a minute after the last refusal at the earliest: a try can hold the
thread for five seconds while it waits for a guard that something blocks, and a slider sends a change at every step.

Explorer shows the taskbar again in several situations: when it restarts, when a display is
plugged in, sometimes when a window asks for attention. `sync` notices within a second and hides
it again, and does so at once when Explorer announces a new taskbar.

### The trial

After a start with `--beside`, "Hide the Windows taskbar" does not write its setting when it is switched on. It asks the core
(`start_taskbar_trial`), which hides the taskbar by the same code and in the same order as above, with the same
guard and the same record, and starts a clock of 20 seconds (`trial.rs`) from the moment the taskbar is gone. The
row in Settings then asks whether to keep it so.

Only the core counts. What the page shows is for the eye, and is corrected by every `info://changed`. When the
time is out the desk's own timer gives the taskbar back, which needs no page and no main thread. Put It Back,
Escape, the switch, closing the Settings window, quitting, and a taskbar that Windows or the core would not hide
all end the trial at once. (The App Grid learns where the dock is when it opens. If the time runs out while it is
open, the dock moves up to make room for the taskbar and stands over the foot of the grid until that is closed.)

Keep (`keep_taskbar_trial`) writes `general.inPlace` while the trial still runs and ends the trial after that; once
the time is out it is refused, and a second Keep, from a double click, is not. If the time runs out between the
check and the write, the taskbar comes back for an instant, the write wakes the desk, and the next look hides it
again: Keep was heard. Nothing else can switch the setting on, neither `set_setting` nor `change_settings`;
anything may switch it off.

The heartbeat is started before the taskbar goes, by the first thing that hides it, in either mode. A program whose
bar and dock cannot be listened to for failures goes on beside the taskbar and may not hide it, and Settings says why
(`unwatched`).

### Restoring

Restoring puts the auto-hide setting back first (a bar made visible while still set to hide would
slide away again), then makes the bars visible, checks, and only then deletes the record and the
sign-in entry. It is safe to do twice and safe to do when nothing was hidden. It happens:

- on quit, when "Hide the Windows taskbar" is switched off, and when Show Windows Taskbar is chosen in the logo menu
  (the switch stays on, and the record and the sign-in entry go all the same: hiding it again writes them anew);
- when the 20 seconds of the trial are out, the person says Put It Back, or the Settings window that asked is closed;
- when WowOS gives up: the web engine failed for good, or the bar no longer answers;
- when Windows asks whether the session may end, so that it is done while there is certainly
  time. If the sign-out is called off, the taskbar is hidden again;
- from the guard, when the shell's process ends for any reason without having done it;
- at the start of every launch, if a record exists;
- at the next sign-in, from the entry made in step 4;
- when someone runs `wowos.exe --restore-taskbar`, which also tells a running copy to let go;
- when the setup program updates or removes WowOS.

A hand-back can fail to finish: Explorer may be restarting at that moment. The record stays on
disk until the taskbar is verifiably back, and while a record exists that the shell is not
using, `sync` tries again every second, in either mode. Once the shell has been told to stop, nothing that
Windows delivers afterwards can make it take the taskbar again.

### The guard

The guard is a program of its own, `wowos-guard.exe`, kept beside `wowos.exe`. It loads no
interface, holds a handle to the shell's process and uses under 2 MB. It restores only what the
process it watched had hidden, so it cannot undo the work of a copy started later.

The guard is needed exactly when someone ends the shell by force, so the same stroke must not
end it. Three things follow:

- It has its own name, so ending every `wowos.exe` by name leaves it running.
- It is not the shell's child, so ending the shell "and its process tree" leaves it running. The
  shell starts `wowos-guard.exe <pid>`, which starts `wowos-guard.exe <pid> --watch` and ends at
  once; a process whose parent has gone is in nobody's tree.
- It is started outside the shell's job where Windows allows.

The shell cannot hold a handle to a process it did not start, so the guard shows it is alive by
holding a named event for as long as it runs. The shell looks for that event before hiding
anything and once a second afterwards. If the guard has gone it starts another, and if it
cannot, it gives the taskbar back. Without `wowos-guard.exe` beside it the shell hides nothing
and Settings says why.

### Reserving screen space

Maximised windows must stop at the menu bar and at the dock. Windows has a mechanism for
this, the one the taskbar itself uses, and `appbar` uses it for hidden windows that exist only to
hold the strips: one for each menu bar and one for the dock. Holding them with hidden windows, and not
the surfaces, means a surface can grow, shrink or reload without the desktop being rearranged. A dock
that hides itself reserves nothing. Reservations are made again when Explorer restarts, and are
released before the taskbar is restored. A strip belongs to one edge of one display for as long as there
is a strip: when the display goes, or the dock goes to another display or edge, the strip is given back
and another is made. Explorer lets a strip at the side begin below the menu bar's and end at the taskbar.

This is done in the taskbar's place and beside it. Without it a maximised window would have its
title and buttons under the bar, which is always on top. Beside the taskbar Explorer moves the
strip of a dock at the bottom up until it clears the taskbar, and the bottom of that strip is then the
floor the dock stands on. Whether Explorer also does so for the taskbar of a second display is written
nowhere, so `appbar::clear_of` makes sure of it. The floor cannot be read from the display's usable area, as it is
before there is a strip: that area ends above our own strip, and a dock placed by it would climb by its
own height with every look.

Explorer is told to let go of the strips when WowOS ends. What it does with them when WowOS is ended
by force is not documented. On the one machine where it was tried (Windows 11, build 26300) the whole
screen was free again within a twentieth of a second, and maximised windows filled it. So beside the
taskbar, as long as the taskbar is not hidden and nothing else needs putting back, there is no guard.

Explorer lays the desktop's icons out in the space that is left, so while WowOS runs the icons of the
lowest rows may move to another column. When it ends they return to their rows and columns if Windows
arranges them ("Auto arrange icons"). Icons placed by hand that had to give way may stay where
Explorer put them; that case has not been tried.

### The shortcuts

Three ordinary system-wide hot keys: Search (Alt+Space), All Windows (Win+Ctrl+Up) and the windows of the
app in front (Win+Ctrl+Down), unless changed or switched off. Each must hold Alt or the Windows key, and none
may be one that Windows or most programs use every day (`keys::may_be_taken`): Alt+F4, Alt+Tab, Alt+Esc, Alt
with an arrow key, and the Windows key with a single letter or digit, an arrow key or Tab. If another program
already has one of them, Settings says so. Space in File Explorer is a hot key too, but [only while a list of
files has the keyboard](#a-look-at-a-file-with-the-space-bar).

A shortcut that Windows refused is asked for again every five seconds, by a timer that runs only while one is refused, so it
works a moment after the other program has let go of it. The log says the refusal once and the success once, and a chord that is not valid
is not asked for again. While [a game has the display](#full-screen-apps) all three are given back, and taken again when it is
gone. Settings is not told of that: a shortcut is reported as it was before the game.

What a shortcut or a corner of the screen asks for takes the same way as a click in a menu (`commands::act`),
so each action is written once.

### The Windows key

A system-wide hot key cannot claim the Windows key by itself, so while the taskbar is hidden a low-level
keyboard hook watches for the key
being pressed and released with nothing in between. Every other use of the key (Win+E, Win+arrow, Win+L)
passes through untouched. On a lone press the release is kept from the system, and a worker thread then
types an unassigned key and the release itself, which makes Windows treat the press as a combination and keeps Start shut.

For this the hook looks at nothing but that key and whether another key came with it. While the app in front uses its
whole display the key is left to that app. The key is taken only while the taskbar is hidden, because
otherwise Start's own button is on screen and the key should keep opening it.

The same hook has a second task, [Alt+Tab](#going-from-app-to-app-with-alttab), while the App Switcher is switched on, also
beside the taskbar. A task that nobody asked for passes every key, and with neither there is no hook. It runs inside
WowOS only, does almost no work per key, and is gone the moment WowOS ends.

Known limits: a window running as administrator in front hides keys from the hook, so there the
key opens Start. Clicking the mouse while holding the key does not yet cancel a tap.

## Data on disk

| What | Where |
|---|---|
| Settings, the arrangement of the App Grid, the folders kept in the dock, the apps hidden from the App Grid, and what the last reset, style or loaded file changed | `%APPDATA%\WowOS\settings.json`, and `settings.json.bak`, the last copy that loaded whole. Beside them, only after a version has changed, `settings.json.v<N>` (see below) |
| Log | `%LOCALAPPDATA%\WowOS\logs\wowos.log`. At 1 MB it becomes `wowos.previous.log` and a new one starts |
| Web engine data | `%LOCALAPPDATA%\WowOS\webview\` |
| Record of a hidden taskbar | `%LOCALAPPDATA%\WowOS\taskbar-hidden.json`, present only while the taskbar is hidden |
| What was on the desktop before WowOS's own picture, and the pictures WowOS drew | `%LOCALAPPDATA%\WowOS\wallpaper.json` and `%LOCALAPPDATA%\WowOS\wallpapers\`, with the copies of the old picture inside it (see [The wallpaper](#the-wallpaper)) |
| The folder of pictures that the person chose for the wallpaper | `%LOCALAPPDATA%\WowOS\wallpaper-pictures.json`: its path, once one has been chosen |
| What Search has learned, only while the person has switched learning on | `%LOCALAPPDATA%\WowOS\used.json`: for each of at most 300 entries what it is (an app, a place of the dock, a page of Windows Settings or one of eight actions), a weight and a day. Never a file, a window, a sum or typed text. Written to `used.json.tmp` first and then put in place; both are deleted when learning is switched off or when Settings is asked to forget it |
| Copies that the person saved, and what the errand of the uninstaller saved | `Pictures\WowOS`, in the person's Pictures folder |
| A settings file | Wherever the person chose in Windows' own window, written once when they ask. WowOS never reads it again unless they ask, and never deletes it |

**Writing the settings.** A change is written about a sixth of a second after it is made, by a
thread of its own, so a burst of changes from a slider is one write and a slow disk is never
felt. The file is written under a new name, flushed, then renamed over the old one. A write that
fails is tried again every five seconds, six times, then every five minutes, and again while the
program ends. Settings says so for as long as the last write has failed.

**The file** is one JSON object: `version` (2), `settings` (what the pages are told), and beside it `grid` (the arrangement
of the App Grid), `folders` (the kept folders), `gridHidden` (the apps hidden from the App Grid) and `undo` (what the last
reset, style or loaded file changed), each left out when it is empty. The four that stand beside `settings` are not among
what the pages are told, and a change of any setting leaves them as they were: `Settings::beside` names each of them in one
place, so that a field added there cannot be forgotten by the writer or the reader (it does not compile).

**Reading them never fails.** The file is read whole first. If it cannot be (one value is a word that this program
does not know, or is of the wrong kind) and its version is not newer than the program's, it is read setting by
setting, for every name of the table (`settings.rs`, `by_name`): a value that fits is taken, one that does not is taken
from the last good copy (`settings.json.bak`, read the same way), and a setting that neither has is at its usual
value. The lists, the App Grid, the kept folders and the journal are read entry by entry, so an entry that cannot be
read loses only itself. A value that this program does not know is therefore not kept, and the next save writes the
usual one. What was read only in part is not written back until a change asks for a write, and a file that was read
only in part is never copied over `settings.json.bak`: the copy that has the value is kept. A file that is cut off,
empty, not JSON or not an object is not read at all, and the backup is used; if that is broken too, the defaults. A file
written by a newer version is not read, and is kept as `settings.json.v<N>` before the first change here replaces it.
WowOS never deletes such a copy. If it cannot make one it does not save, and says so.

**Version 2, and the version before.** Version 2 adds settings, those of `appearance` among them, and the `undo` entry. A
file of version 1 is read as before, and a setting it does not have is at its usual value (a file from before the choice of
glass comes up with the glass of the liquid kind, and everything else as the person had it). A setting that is added later
does not change the version: a file without it is read whole, and it is at its usual value. The first save that replaces a
file of an older version keeps it once, unchanged, as `settings.json.v1`, and never over another file (`.v1.1` and so on when
the name is taken, 20 at most). A copy that cannot be made does not stop the save.

**An older program** does not read a file of version 2, as it does not read any newer one. It falls back to its
backup, and then to the usual settings. After the second save of this version the backup is of version 2 as well, so
an older program started then has the usual settings, and keeps the file it could not read as `settings.json.v2` when it
first saves. Going back with the old settings is a copy by hand: close WowOS, copy `settings.json.v1` over
`settings.json`, and start the older one. The settings changed since then are not in that copy. Going forward again
with what the newer one had is the same with `settings.json.v2`, and then the changes made by the older one in
between are not in it. Nothing merges the two, because a guess about which of two files is right could lose a
setting without a word.

**The first run** starts the dock with the apps pinned to the taskbar and writes them to the file
like any pins the person makes. The dock keeps at most 200.

**The welcome** is the short tour that Settings shows once, at the very first start. A start is a first one when
there is neither a settings file nor its last good copy (`settings::never_saved`), which is read once, at the
start; an older program's file means the person is not greeted. The file comes with the first change, which is
usually the taskbar's pins taken over at a first run, and at the latest when the welcome comes onto the screen,
a moment after the bar and the dock. So the welcome still comes in the run that began as a first one, but a
first run that ends while it is held back (a film has the whole display) does not greet at the next start:
`--welcome` and About are there for that. The decision is a plain function (`welcome::due`, in
`src-tauri/src/welcome.rs`) asked from the look thread, once the desk has started, until it says Show or Never:
it waits while a game or a film has the whole display (`COVERED`, the front window's `fullscreen`) or Search,
the App Grid, All Windows, a menu or the Control Hub is open, and it never comes in safe mode, under
`WOWOS_PROFILE`, or at a start at sign-in (a start while the sign-in list already names this very program, since
the entry itself carries no mode). Making the window takes a second or so, and the same is asked once more when
it has drawn itself (`welcome::entrance`): if a film has begun since, it goes again unseen and the wait goes on.
`wowos.exe --welcome` asks for the welcome at any start, and Settings, About, Show the welcome, while the
program runs. It is no new window kind: the core opens Settings with the word `welcome`
(`overlays::open_settings`), and the frame (`Settings.svelte`) shows `Welcome.svelte` in place of the tabs and
the page. What the person chooses in it is written at once, like anywhere in Settings; Skip, Done and Escape
only end it. By then the taskbar has gone, so the first step says where it is found again, and the fourth has its
switch. After a start with `--beside` that row is the one that asks back: it is [the
trial](#the-trial), Escape is Put It Back while its question is up, and leaving the welcome, or going back a
step, ends a trial that nobody has answered. The window takes the keyboard only when the person has touched
nothing since the start. Otherwise it is put above the others without being activated (`surface::show_quietly`),
and not by the toolkit, whose `show` takes the keyboard where Windows lets it and whose `set_focus` fakes an Alt
key press to get it.

**The folders kept in the dock** are in the same file: full paths, and the names that Windows shows for
them, under `folders` beside `settings` and `grid`. With none kept there is no such entry. A page is told
the names, and never the paths ([Folders kept in the dock](#folders-kept-in-the-dock)).

`WOWOS_PROFILE=<folder>` moves the first three into that folder, for trying things out and for tests, and the wallpaper's
record and folders with them, and its saved copies into `Pictures\WowOS` inside it. What Search learned and the folder of
pictures lie in the same folder as the wallpaper's record, so they move too. The taskbar record stays where it is, because
any copy of the program must be able to find it.

**What the uninstaller deletes.** Nothing, unless the person ticks "Delete the application data" (or runs it with
`/DELETEAPPDATA`; an update never does). Then it deletes `%APPDATA%\WowOS` whole (the settings and their copies) and
`%LOCALAPPDATA%\WowOS` whole: the log, the web engine data, the wallpaper's record, pictures and copies, `used.json` and
`wallpaper-pictures.json`. There is one exception. While the record of a hidden taskbar or the record of the wallpaper must
be kept (see [Restoring](#restoring), [The wallpaper](#the-wallpaper) and [INSTALLER.md](INSTALLER.md)), the folder stays,
and what no way back needs is deleted from it: the web engine data, the log, `used.json` (with a `used.json.tmp`) and
`wallpaper-pictures.json`. Two tests hold the names of those files in the script to the ones that the program writes.
It never deletes `Pictures\WowOS`, a settings file that the person saved, or the person's own folder of pictures, which WowOS
only points Windows at.

**Starting at sign-in is not a setting in the file.** It is the presence of one value in the
person's own list of start-up programs in the registry, and Settings shows whatever is there. The
value is the program's path alone, so what starts then is a plain start: it takes the taskbar's place unless
the person has switched that off. It is
not changed in safe mode or under `WOWOS_PROFILE`, and is refused for a program in a build folder.

## Privacy and security

Nothing about the person leaves the computer:

- There is no telemetry, and WowOS makes no network requests. "Search the web" opens the person's own browser, at the address
  of the person's own web search if they gave one. That address (`search.webAddress`) must be `https`, with the place of the
  search in it once. A settings file never brings it, so a file from somebody else cannot send the person's searches
  elsewhere.
- The web engine is kept off the network. Left to itself it asks Microsoft for its configuration at
  every start and looks for a proxy, although every page comes from the program. WowOS starts it with
  background requests and proxies switched off, and with a rule that knows no name but this
  computer's own (`BROWSER_ARGS` in [main.rs](../src-tauri/src/main.rs)). The rule also covers what a
  later version of the engine may want to ask, as long as it asks through its own network service. One
  part does not: a library for accounts looks up who is signed in to Windows and fetches their profile
  from Microsoft, some seconds after the engine's second start in the same folder and every later one. Two of the
  engine's features are switched off for that, and it then finds no account and asks nobody.
  Microsoft does not promise that such switches stay the same, so this is worth a look now and then:
  [tools/watch-network.ps1](../tools/watch-network.ps1) lists every connection that is made.
- What Windows itself records about programs, such as crash reports, follows the person's Windows
  privacy settings. WowOS adds nothing to it. What the web engine writes down when it fails is not sent,
  whatever those settings say, and is [deleted](#when-the-web-engine-fails).
- The screen is never captured. The live pictures of windows, and the one of the desktop in All Windows, are
  drawn by Windows, and WowOS cannot read them.
- The keyboard hook records nothing. It is there only for the Windows key, while the taskbar is hidden, and for Alt+Tab while the App
  Switcher is switched on. While it is there, Windows asks it about every key; it looks for its own, lets every other
  one pass, and keeps none.
- Quick Preview needs no hook. In File Explorer, WowOS is told of Space, and of Escape while a preview is open. To see
  how a file came to be selected it also asks whether an arrow key, another key for moving in a list, or a mouse button
  was pressed. It sees nothing of what is typed.
- To know whether a game has the display, WowOS reads which program files Windows' Game Bar has taken for games
  ([Full-screen apps](#full-screen-apps)). They are held in memory only.
- What is in Downloads, or in a folder that is kept in the dock, is read when the person clicks on it, and
  forgotten when the panel closes. Quick Preview reads a file when it is to be shown, and forgets it when the
  preview goes. WowOS holds names, texts and pictures in memory only, and has the web engine keep nothing of
  them. Windows may keep the pictures that it makes, as it does for its own windows.
- The pane beside a file in Search reads what Quick Preview shows without opening the file: its kind, size and time, how many
  things a folder has, how large a picture is, the first 8 KB of a text, and the name of the app that opens it. Search names
  the file by the number of the set of results and the row, never by a path. Nothing is read from a place on the network or
  from a file that is kept only in the cloud, and at most two files are looked at at a time. What is read is held in memory
  only.
- Search can learn what the person opens, so as to put it a little higher. It is off until the person switches it on. It
  keeps a key and a weight for what is harmless (an app, a place of the dock, a page of Windows Settings, one of eight
  actions of WowOS's), at most 300, and never a file, a window, a sum, what was typed, a power action or quitting. They are
  in a file of their own, which is deleted when learning is switched off or when the person asks Settings to forget it, and
  which no settings file brings. A run with `WOWOS_DRY` keeps them in memory only.
- What WowOS does write down about the person's files is which folders are kept in the dock, and the folder of pictures that
  the wallpaper may show: their paths and names, in `settings.json` and in `wallpaper-pictures.json`. What is in those folders
  is not written down.
- The wallpaper is drawn on this computer, and nothing is downloaded. Before its first change WowOS keeps a copy of the
  picture that was on the desktop, in its own folder, and writes down which file it was (and, if it was a slideshow, its
  items). When the source is a folder of the person's pictures, the record also names that folder. WowOS never moves, changes
  or deletes a picture in it: Windows runs the slideshow. A page is told none of that, and never a path: the folder is told
  by the last part of its path ([The wallpaper](#the-wallpaper)).
- A settings file that the person saves holds no path and no pinned app, nothing about what starts at sign-in or the taskbar,
  nothing of the wallpaper and no web address. It is written only where the person chose in Windows' own window, and one that
  is read is taken name by name through the checks of a change by hand, up to 4 MiB.
- The log holds counts, kinds and error codes. It never holds what was searched for, file or folder names,
  window titles or addresses.

Nor does a release say who built it. The compiler writes the paths of source files into a program, and
most of them lie in the builder's home folder. `npm run release`
([tools/release.mjs](../tools/release.mjs)) has it write something else and searches the finished programs
for such folders, and the setup script refuses a program that names one.

The pages are treated as something that could go wrong. They load only local content, and what
they may ask is narrow:

- A content security policy forbids remote scripts, forms, plug-ins and a changed base address.
  Pictures come only from the page itself (from its files, or made by it) and from the local addresses for
  icons, for glass, for the designs of the Wallpaper page and for Quick Preview. A frame can come only from Quick Preview.
- Only the page that a window was made for may ask for anything. What a frame in it asks for is refused.
- Of Tauri's own commands a page may use only the two that start and stop listening to events.
- A page names things and the core looks them up: a window the tracker lists, an app the shell
  knows, a row of an answer the core gave. It never sends a path.
- An address a page asks to open must be a Windows Settings page or a web page.
- The dock's pins, the folders kept there, the arrangement of the App Grid and the apps hidden from it change only through
  the commands made for that, and a setting only through its name and with a value that passes its checks. A folder is kept
  only as the person chose it in Windows' own window or dragged it in from another program: no page names the path of one.
  The same holds for the folder of pictures, which only the Settings window can have chosen. Each command that is for one
  window refuses the others by their label.

## Performance

Measured on the development machine (1920 by 1200 at 125%) on 24 December 2026, with the taskbar in place. The first three rows are from a release build. The opening times are from a development
build, which a script can drive; a release build should not be slower.

| Measure | Budget | Measured |
|---|---|---|
| Idle processor use | Under 0.5% of one core for the program itself | 0.25 to 0.4% for the program and 0.6 to 0.75% for the web engine, over 50 seconds. The pages do nothing then but set the clock once a minute, so the engine's share is its own |
| Private memory, everything | Under 250 MB with the web interface | 225 to 247 MB with liquid glass (version 0.2.0, four starts on 26 December), of which the program itself is about 17 MB |
| Bar and dock on screen after start | Under 1.5 s | About 0.6 s; the first start after the computer has started has not been measured and will take longer |
| A menu or panel opens | Under 100 ms | 37 to 72 ms. The Control Hub: 54 ms the first time, then 22 to 50 ms, and its page about sound 36 to 59 ms. The newest files of Downloads, out of 19: 61 to 76 ms the first time, then 22 to 42 ms |
| Search or App Grid opens | Under 400 ms the first time, 100 ms after | About 230 ms, then 26 to 53 ms |
| Quick Preview opens, with a text | Under 400 ms the first time, 100 ms after | 165 to 207 ms, then 20 to 28 ms |
| All Windows opens, with five windows | The same | About 200 ms, then 21 to 34 ms. The windows are in their places a third of a second later, with no frame left out at 60 a second |

Memory is only just within its budget, and nearly all of it is the web engine's. What the pages take while they start is not given back by the
graphics driver, so every window begins very small (`FIRST_SIZE` in `src-tauri/src/main.rs`): that alone saved about 30 MB. The remedy is the
native renderer on the roadmap. Measured with a development build: the window for the previews takes about
5 MB, for as long as they are switched on, and the menu bars of further displays add nothing that shows.

Quick Preview costs next to nothing while it shows a text or a picture. With a film or a PDF the web engine
takes about 200 to 260 MB more. Half a minute after that has gone, all but 60 to 100 MB are free again. The rest
stays with the engine's graphics process, and does not grow with the number of files that are looked at. Neither
giving up the window nor the engine's own switch for using less memory (`MemoryUsageTargetLevel`) changed that.

## Names

Several familiar names for desktop features are registered trademarks of Apple (among them
Launchpad, Spotlight, Finder, Mission Control and Stage Manager). WowOS uses plain names:

| Feature | Name in WowOS |
|---|---|
| Top bar | Menu Bar |
| Bottom launcher | Dock |
| Full-screen app launcher | App Grid |
| Launcher and finder on a key | Search |
| Every open window side by side | All Windows |
| Corners that do something | Screen Corners |
| Quick switches and sliders | Control Hub |
| Keeping the computer from going to sleep | Keep Awake |
| Calendar column | Today |
| Preview on Space | Quick Preview |
| Translucent material | Glass, in two kinds called liquid and frosted |

The product name lives in `src-tauri/tauri.conf.json`, the package files, the folder name used
by `wowos_shell::settings`, and `ui/src/lib/strings/`.

Up to version 0.3.2 the program was called Oriel, and that name is kept where a copy from then and a copy of today
have to understand each other, or where a person's own things carry it:

| Where | What is kept, and why |
|---|---|
| `instance.rs`, `NAME`; `desk.rs`, `CLASS` and its message numbers | The claim on the session is still `Local\Oriel.Shell.Instance` and the class of the desk's windows `OrielDesk`. A copy from then and one of today so never run at once, and each can ask the other to quit. Two at once would each think the taskbar theirs to hide and to give back. |
| `settings.rs`, `folder_under` | Somebody whose `%APPDATA%` or `%LOCALAPPDATA%` holds a folder Oriel, and no folder WowOS that the program has used already (one with `settings.json` or `logs` in it), goes on with that folder: settings, the notes of the taskbar and of the wallpaper, the log. Nothing is moved or copied. Everybody else gets a folder WowOS. The setup file knows only the folders named WowOS: see [INSTALLER.md](INSTALLER.md#if-your-folders-are-still-named-oriel). |
| `settings.rs`, `adopt_earlier_variables` | A variable `ORIEL_X` in the environment counts as `WOWOS_X` unless that one is set too. A script from then keeps a trial away from the person's settings and desktop with `ORIEL_PROFILE`, `ORIEL_SAFE` and `ORIEL_DRY`, and must go on doing so. |
| `settings_file.rs` | A settings file that was saved then has the mark `"oriel"` where one of today has `"wowos"`, and so has the note of the folder of pictures. Both are read; `"wowos"` is written. |
| `autostart.rs`, `NAME_BEFORE` | A value Oriel in the person's Run list counts as the entry for opening at sign-in where there is none called WowOS, and is removed whenever that one is written or deleted. |

The folder Oriel in Pictures, with the copies of designs that a person saved then, is theirs and is left alone: new copies go
into a folder WowOS beside it. All of this can go once no copy older than 0.4.0 is in use anywhere.

Typeface: Segoe UI Variable, which is part of Windows 11. No font is bundled.

## Building and checking

Both are described in [CONTRIBUTING.md](../CONTRIBUTING.md), and the setup program in
[INSTALLER.md](INSTALLER.md). The usual Rust toolchain for Windows should work, and a machine
without Microsoft's Build Tools can use llvm-mingw, which is the route the project has been built
with so far.

Checking a change has four parts:

- **Unit tests** for everything that can be decided without Windows, in both languages: layout, identity rules, search
  ranking, the calculator, the Windows-key state machine, the taskbar record, the watchdog's decisions, the overlays' record,
  the table of settings and the limit of the glass (both held to the same numbers in the two languages), the painter's
  pictures (held to numbers written down), the wallpaper's worker and its way back (against a desktop that exists only in
  memory), the journal of Undo, the settings file, and what Search learns. Where Rust and the pages must do the same sum, one
  file of cases is read by the tests of both (`crates/wowos-shell/src/*_cases.json`): the limit of the glass
  (`glass_limit_cases.json` and `glass_around_cases.json`, written by `limit_cases.py` and `around_cases.py`), the sizes of the dock (`dock_metrics_cases.json`), the box of
  Search (`search_box_cases.json`), the order of the pins (`dock_reorder_cases.json`) and the rule for the person's own web
  address (`web_address_cases.json`, which the stage's stand-in for the core is held to as well). A case that one language
  gets wrong fails there by name. The table of glass steps and the table of settings are held the same way, as one file that
  the core and the pages both read.
- **The probe**, which prints what the core sees on a real desktop, and **the stage**, which draws every surface in a
  browser, against a stand-in for the core. The address of the stage takes switches for what the stand-in pretends (a folder
  that is gone or empty, two displays, a wallpaper with no clear hue and so on), listed in
  [CONTRIBUTING](../CONTRIBUTING.md#work-on-the-interface-in-a-browser).
- **A run of the real program.** Development builds have switches that make a disk slow, a server silent or a page fail, and
  one that keeps every action from reaching other programs ([CONTRIBUTING](../CONTRIBUTING.md#switches-for-testing)). Two
  more stand in for the person's choices: `WOWOS_CHOOSE=<path>` answers every file or folder window with that path and shows
  none, and `WOWOS_ALL_DESIGNS=1` offers every design of the painter ([The painter](#the-painter)). Release builds have none
  of them and never read these two.
- **The ways out.** For the taskbar there is a list of ways the program can end that must each
  leave the desktop as it was.

**How far the newest parts have been tried.** All tests, in Rust and in the pages, pass, and everything was looked at in a
browser against the stand-in. In the real program, by a script, on one computer with one display, at night: the four looks of
the dock at three edges, the menu bar in two rounded pieces (a click in the gap belongs to the bar), the App Grid as a window
and in every size of icon, Search with the pane for a file, with web results off and with learning on and off, the styles
with their one Undo, a settings file saved, loaded and undone, the designs of the wallpaper drawn, and a folder of pictures
as a dry run, which does not touch the desktop. Nobody has tried any of it by hand. Not tried by anybody: the slideshow of a
folder on a real desktop, a new picture every day over a midnight, several real displays, a game while any of it runs, and
the setup program with the new files. The ring of the marks in the look Bare, and the mends for the keyboard, screen readers,
contrast themes and very large text, have not been tried in the real program by anybody.

A workflow for continuous integration is written but has not run yet, because the repository has
not been published.
