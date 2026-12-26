# Contributing to WowOS

This page covers how to build WowOS, how to check a change, and the rules a change has to keep.
How the program works is in [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md).

## Before you start

Thank you for wanting to help. A few things make it go well:

- **Say what you plan first.** For anything larger than a small repair, open an
  [issue](https://github.com/prateeekranga/WowOS/issues/new/choose) and wait for an answer, so that nobody builds
  what will not be taken. What is planned, and what has been left out on purpose, is in
  [docs/ROADMAP.md](docs/ROADMAP.md).
- **One subject per pull request**, with what changes for the people who use WowOS and how you checked it. The
  template asks for both.
- **Say how far you tried it.** This project writes down what has been seen to work and what has only been through
  the tests. "Not tried on a second display" is a good sentence. A guess that reads like a fact is not.
- **Something new that changes the desktop starts switched off**, unless it repairs a fault. A person who updates
  should find their desktop as they left it.
- **Only your own work**, or work whose licence allows it and which you list in [docs/ASSETS.md](docs/ASSETS.md).
  Nothing from another shell, and nothing from Apple or Microsoft products: see [Rules for a change](#rules-for-a-change).
- **Your contribution is released under the project's [MIT licence](LICENSE).** By sending a pull request you agree
  to that, and say that it is yours to give.
- Everybody who takes part keeps to the [code of conduct](CODE_OF_CONDUCT.md). A security problem goes to
  [SECURITY.md](SECURITY.md), not to a public issue.

You do not have to write code to help. Trying WowOS on a computer that is not like the one it was written on
(several displays, other scalings, a taskbar that hides itself or stands at the side), and writing down exactly
what you saw, is worth as much.

## Set up

You need Windows 11 (22H2 or later), [Rust](https://rustup.rs) 1.90 or later and
[Node.js](https://nodejs.org) 24 or later. Then:

```powershell
npm install
```

Rust needs a linker. There are two ways to get one.

**With Microsoft's C++ Build Tools.** This is the usual setup for Rust on Windows and should need
nothing more. The checks on GitHub run this way (see [Continuous integration](#continuous-integration)):
the code compiles and the tests pass. A release build and a start of the program made this way have
not been tried yet, so if you do, please say how it went.

**Without them.** This is the route the project has been built with so far. It needs no installer
and no administrator rights:

```powershell
.\tools\get-toolchain.ps1     # once
. .\tools\dev-env.ps1         # in every new terminal; note the leading dot
```

The first script downloads a pinned release of [llvm-mingw](https://github.com/mstorsjo/llvm-mingw)
into `.toolchain\`, checks its SHA-256 and installs the matching Rust toolchain
(`stable-x86_64-pc-windows-gnullvm`). The second puts both in front for the current terminal
only. Nothing on the machine is changed. On a machine short of memory, pass `-Jobs 2` to the
second script.

Text files have LF line endings (see [.gitattributes](.gitattributes)). Set your editor to keep them.

### If your antivirus removes a build script

With debug information switched on, an antivirus program has taken a freshly compiled build script
of one dependency for malware and deleted it, which fails the build with "os error 225". The
`[profile.dev]` section of [Cargo.toml](Cargo.toml) therefore keeps `debug = 0` and
`incremental = false`. Please leave those as they are. If you need a backtrace, set
`debug = "line-tables-only"` locally and do not commit it. Do not ask people to add antivirus
exclusions.

## Work on the interface in a browser

Most interface work needs no build of the program at all:

```powershell
npm run dev
```

Open <http://127.0.0.1:1420>. This is the **stage**: a fake desktop holding every surface (bar,
dock, panels, Search, App Grid, Settings) wired to a stand-in core with realistic data. Changes
to files under `ui/` appear at once.

The stand-in core is [ui/src/lib/mock/core.ts](ui/src/lib/mock/core.ts). It implements the same
commands and events as the real one, and follows the same rules. **When you add or change a command
or event, change both**, and the types in [ui/src/lib/types.ts](ui/src/lib/types.ts).

A single surface can be opened by itself with `?surface=<name>`, for example
<http://127.0.0.1:1420/index.html?surface=settings&section=search>. Pages open in the same browser
profile share one stand-in core and see each other's changes; use a separate profile if you do not
want that.

The fake desktop has a File Explorer that is not drawn, with a file of every kind for Quick Preview. Click the
wallpaper, press `Space`, go on with the arrow keys, and leave with `Escape`.

A file (`Letter.txt`) and a folder (`Trips`) lie on it as well. Take one with the pointer and carry it to the dock, as a drag
from File Explorer would go. The folder, let go between two icons next to Downloads, stays there. Either one, let go over
Downloads, the Recycle Bin or a kept folder, goes into it and is gone from the fake desktop. Add Folder… keeps the next of
four made-up folders.

Some things are made up so that rare cases can be seen: a search for `wowos-busy`, `wowos-slow`,
`wowos-unavailable` or `wowos-failed` shows what Search says when files cannot be looked for, the app
called Store never starts, and `displays=2` in the address gives the fake computer a second display,
for the settings that are only there with several
(<http://127.0.0.1:1420/index.html?surface=settings&section=bar&displays=2>). `radios=` gives it other radios for
the Control Hub: `refused` (Windows does not let apps switch them), `failed` (switching does not work), `held` (a
key on the computer holds them off), `none`, or `cable` (it is on a network cable).

The App Switcher is off, as in the program, and the computer keeps Alt+Tab for itself, so the stage borrows the key above Tab. Switch it on
with `?switcher=on` (or in Settings), hold `Alt` and press `` ` ``: that opens it on the app before the one in front and goes on to the next each
time. `Shift` turns it round, the arrows, `Home`, `End`, `Enter` and `Escape` do what they do in the program, a click on an icon goes there,
and letting go of `Alt` goes to the one chosen.

The address of the stage is how a case is called up, and every case below can be put in a link. They can be
joined with `&`:

| In the address | What it does |
|---|---|
| `?surface=<name>` | One surface by itself, as above. |
| `&section=<word>` | Settings opens at that page, or at that row if the word is the name of a setting (`section=dock.size`). `section=welcome` shows the welcome of the first start, and `&step=3` its third step. |
| `&seat=<number>` | The menu bar of that display: 0 is the main one, then the others in the order of `displays`. |
| `?displays=2` | A second display. |
| `?radios=refused`, `failed`, `held`, `none`, `cable` | Other radios, as above. |
| `?load=none` | The computer cannot say how hard it works, so the Control Hub has no readings of the processor and the memory. |
| `?battery=none`, `low`, `charging`, `saver`, `full` | A battery in another state, or none. |
| `?brightness=none` | A computer whose brightness cannot be set. |
| `?music=none`, `paused` | No track, or one that is paused. |
| `?sound=muted`, `zero`, `full` | The volume in another state. |
| `?names=long` | Names as long as untidy computers have them, one of them written right to left. |
| `?switcher=on` | The App Switcher is switched on (see above). |
| `?apps=<number>` | The App Switcher offers that many made-up apps instead of the dock's running ones: `1`, `7`, `30` and `60` show a sheet with a single app, a usual one, one with smaller icons, and one that has more apps than fit in the row. With `?names=long` the second one has a very long name (`&long=<number>` for another). |
| `?surface=switcher&at=<number>` | The sheet by itself, with the app at that place chosen. |
| `?material=liquid`, `frosted` and `?glass=clear`, `thin`, `standard`, `dense`, `solid` | The kind and the strength of the glass that the person of the stand-in starts with. |
| `?accent=<word>` and `?text=light`, `dark` | The accent (one of the words of `appearance.accent` in the table), and the colour of the text on glass, that the stand-in starts with. `?accent=none` is another thing: a wallpaper that has no colour to take an accent from. |
| `?look=tiles`, `list`, `board`, `rings` | The look of the Control Hub that the person of the stand-in starts with. |
| `?modules=` and `?switches=` | The parts of the Control Hub and its quick switches that the stand-in starts with: `all`, `none`, or words with commas (`?modules=sound,display,readings`, `?switches=lock,dark,nightLight`). A list is cleaned as the core cleans one: known words, each once, in the order given. |
| `?today=apart`, `tab` | Whether the day (the calendar) is a panel of its own or a tab of the Control Hub, which the person of the stand-in starts with (the setting `hub.today`). |
| `?designs=all` | Offers every design that the painter has drawn, one that waits as well (see "A design for the painter"). A development build of the program does the same with `WOWOS_ALL_DESIGNS=1`. |
| `?wallpaper=other`, `refused`, `safe`, `spotlight`, `kept`, `empty`, `gone` | How the stand-in computer is as to the wallpaper, for the Wallpaper page. `other`: the person chose another picture since, which stays until they choose one of WowOS's. `refused`: the last change was refused or failed. `safe`: nothing is set, as in safe mode. `spotlight`: what was there before was Windows Spotlight. `kept`: a putting back did not work on every display. `empty` and `gone`: the folder of own pictures that is chosen next holds no picture that Windows shows, or is not there any more. The stand-in draws no wallpaper and changes no desktop: it only says what the real worker would say. |
| `?transparency=off` | Windows has transparency effects off: every surface is solid, and the Appearance page cannot choose a strength. |
| `?motion=off` | Windows has animations off. |
| `?windows=<six hex digits>` | The accent colour that Windows has, for example `?windows=0078d4`. |
| `?wall=<word>` | Another picture behind the glass, to see it over the worst ones. `white`, `black`, `checks`, `busy`, `bright`, `dark` and `lines` are drawn by the stage. Any other word of letters, digits and dashes (up to 64) names a JPEG, `/walls/<word>.jpg`. The repository has no such folder: to try one, put a picture of your own in `ui/public/walls/` and leave it out of your change (Vite copies that folder into a build). That way of using it has not been tried. |

The glass, the accent, the text colour and the choices for the Control Hub are only where the person of the stand-in starts: they can be changed
on the pages Appearance and Control Hub, and Reset This Page puts back the usual values of the table, not these. `transparency`,
`motion` and `windows` stand for what Windows says, which the person cannot change from the stage. A word that
means nothing is ignored, except after `surface=`, where it is an error.

Windows' own windows for choosing a file or a folder are not on the stage. Save Settings and Load Settings on the General page
work on a file that the stand-in keeps in memory, and Choose Folder on the Wallpaper page takes a made-up folder of pictures.
`core.choosing` in the stand-in core says what the person does in such a window (chooses, cancels, or finds one open
already), for a test.

## Run the program

A development build loads the interface from the dev server, so keep `npm run dev` running, then:

```powershell
cargo run -p wowos
```

Development builds start in **safe mode**: they touch nothing outside their own windows. The
modes are described in the [README](README.md#running-modes).

Useful while developing:

| | |
|---|---|
| `--quit-after <seconds>` | The program ends by itself, counted from its start. It also ends a start that is stuck. |
| `--quit` | Starts nothing: asks the copy that runs from the same file to quit, and waits for it. Exit code 1 if it still runs after 20 seconds, which it may well do while files dropped on Downloads or on a kept folder are being copied. A copy in safe mode cannot be asked. |
| `--report` | Prints what the program holds (windows, threads that wait, counters) 3, 6 and 9 seconds after it is up. |
| `--welcome` | Shows the welcome of the first start at this start, which a development build in safe mode or under `WOWOS_PROFILE` would not show by itself. To see it in a browser: `?surface=settings&section=welcome`, and `&step=3` for the third step. |
| `WOWOS_PROFILE=<folder>` | Keeps settings, logs, browser data, what Search has learned and the folder chosen for the wallpaper in that folder instead of your own, and leaves the list of apps that open at sign-in alone. **Use it for anything that changes a setting**, so a test never edits real settings. It also keeps the wallpaper from being set or put back. |
| `WOWOS_SAFE=1` | Forces safe mode whatever the command line says. |

A build with the interface inside it, which needs no dev server:

```powershell
npm run release
```

This builds the interface and then both programs, into `target\release`. The first run compiles every
library again. Use it rather than `cargo build --release`: the compiler writes the paths of source files
into a program, for its error messages, and most of them lie in the home folder of whoever builds, so the
program would tell everyone your Windows user name. [tools/release.mjs](tools/release.mjs) has the compiler
write something else, and then searches both programs to make sure. To search another file, such as a copy
you are about to send, run `node tools/release.mjs --check <file>`.

`wowos-guard` is the small program that puts the taskbar back if WowOS is ended by force. WowOS
looks for `wowos-guard.exe` beside itself and will not hide the taskbar without it, so build
both whenever you mean to run it in the taskbar's place. In development that is
`cargo build -p wowos -p wowos-guard`.

### Switches for testing

These exist in development builds only. A release build does not contain them.

| | |
|---|---|
| `WOWOS_DRY=1` | Everything that would act outside WowOS's own windows and profile is written to the log as `dry: would ...` and not done: starting apps, opening files, closing or minimising windows, sending keys, power, radios, sound, and the wallpaper (setting it, starting the slideshow of a folder, putting it back, saving a copy, keeping a record of what is on the desktop). The windows for choosing a file or a folder are not shown, and are answered with "cancelled" (`WOWOS_CHOOSE` below answers otherwise). What Search learns is kept in memory and not written. Bringing another app's window forward still happens, except by holding files over its icon and by the App Switcher. A script that drives the pages can play the App Switcher without a key: the command `debug_switcher` takes the steps `begin`, `begin back`, `next`, `back`, `first`, `last`, `go`, `let go` and `escape`, works only in a dry run, and there in safe mode too. |
| `WOWOS_CHOOSE=<path>` | The answer to every window for choosing a file or a folder (Save Settings, Load Settings, Choose Folder for the wallpaper): no window is shown, and the path is taken as chosen. For Save Settings it is the file to write, for Load Settings the file to read, for Choose Folder a folder. A value that is not a full path counts as "cancelled"; an empty one is as if the variable were not set. It works with `WOWOS_DRY=1` too: a settings file is then really written or read at that path, and nowhere else, so a script can save and load a settings file without a person. The folder chosen for the wallpaper is kept in memory only in a dry run. |
| `WOWOS_ALL_DESIGNS=1` | The Wallpaper page offers every design that the painter has drawn, one that waits as well. The stage does the same with `?designs=all`. |
| `WOWOS_MAY_SET_WALLPAPER=1` | Opens the two locks that keep a development build from setting the wallpaper (safe mode, and a profile folder), and nothing else: `WOWOS_DRY` still wins, and a display from `WOWOS_DISPLAYS_FILE` is pretend and is never set. A release build never reads it. Read the section on the wallpaper below before you use it. |
| `WOWOS_DEVTOOLS_PORT=<port>` | Opens the browser engine's debugging port on this computer, so the surfaces can be inspected, or driven with [tools/drive.mjs](tools/drive.mjs). |
| `WOWOS_DISPLAYS_FILE=<file>` | WowOS believes that the computer has the displays in the file, one a line, the main one first: `left,top,width,height,scale` and optionally `,<height of its taskbar>`, in physical pixels. The file is read all the time, so changing it is like plugging a display in or pulling it out. No room is kept on them. Two halves of your own display (`0,0,960,1200,1.25` and `960,0,960,1200,1` on one of 1920 by 1200) let you see both. |
| `WOWOS_POINTER_FILE=<file>` | The dock and the corners of the screen believe the pointer is where the file says (`x,y` or `x,y,b` in physical pixels; `b` is 1 while the button is down) and ignore the real one. |
| `WOWOS_OVERVIEW_OF=<process id>` | All Windows has only the windows of that process, and not the desktop, so that a test shows nothing of what you have open. `<process id>,desktop` keeps the desktop. |
| `WOWOS_QUICK_FILE=<file>` | Says what is selected, for Quick Preview without File Explorer and without a key. The file holds the path of what is to be shown, or nothing to put the preview away, and is read each time it is written. `space` or `escape` in it does what that key would do in the list of files that has the keyboard, which takes a run that is not in safe mode. |
| `WOWOS_NO_KEYBOARD=1` | Search, the App Grid, All Windows and the menus and panels open without taking the keyboard, for tests on a computer that is in use. |
| `WOWOS_DRAG_FILE=<file>` | Plays a drag from another program each time the file is written, without a pointer. One thing a line: `file <path>` for each file or folder that is dragged, then `over <x>,<y> <milliseconds>`, `drop <x>,<y>` or `leave`, in physical pixels. The log says what the dock answered. Without `WOWOS_DRY=1` the files are really opened, moved or thrown away. Folders only, let go between the kept folders, are kept even with `WOWOS_DRY=1`, because that changes nothing but WowOS's own settings: use `WOWOS_PROFILE`. |
| `WOWOS_DROP_FOLDER=<folder>` | Stands for Downloads: what is dropped there goes into that folder instead of yours, and a click on Downloads shows what is in it. |
| `WOWOS_SEARCH_FOLDER=<folder>` | Search finds the files that lie in this folder and none of yours. |
| `WOWOS_FORCE_QUIT=yes\|no` | Answers the Force Quit question. |
| `WOWOS_SILENT=1` | Messages the program would show in a box go to the log. |
| `WOWOS_STALL=<what>` | Holds a step, to see that nothing waits for it for ever: `start:<s>`, `setup:<s>`, `pages`, `exit:<s>`, or the main thread with `main:<after>:<for>`. |
| `WOWOS_FAIL=setup` | Makes the setup fail. |
| `WOWOS_START_BY`, `WOWOS_SETUP_BY`, `WOWOS_PAGES_BY`, `WOWOS_EXIT_BY`, `WOWOS_HEARTBEAT` | Shorten the limits of a start, an ending and the look at whether the program still answers, in seconds. |
| `WOWOS_ENGINE_TEST=<surface>:<s>[:<kind>]` | Pretends that a process of the web engine failed: the one that draws the page, unless the kind says `hung`, `frame`, `utility`, `gpu`, `browser` or `sandbox`. |
| `WOWOS_SAVE_HOOK=<what>` | Makes the disk misbehave: `stall:<s>`, `fail:<n>`, `pause:<s>`, `slow:<s>`, separated by commas. |
| `WOWOS_ICON_STALL`, `WOWOS_START_STALL`, `WOWOS_OPEN_STALL` | Hold every icon lookup (of made-up places only), start or opening for that many seconds, as a server that does not answer would. |
| `WOWOS_GIVEN_UP_SECS`, `WOWOS_KEEP_HIDDEN_SECS` | Shorten how long a stuck start keeps its place, and how long a hidden Search or App Grid window is kept. |

Each of these is also read under the name it had while the program was called Oriel (`ORIEL_PROFILE` for
`WOWOS_PROFILE`, and so on), unless the one with today's name is set too: scripts from then keep a trial away from
your settings and your desktop with them, and must go on doing so. Use the names above in anything new.

Each is explained in the comment where the code reads it.

## Check a change

Run all of these before proposing a change:

```powershell
cargo check --workspace --all-targets
cargo test --workspace
npm run check
npm test
```

The release program embeds the built interface, which the commands above do not compile. If a
change touches the program's start-up, its windows or what it ships, also run:

```powershell
npm run build
cargo check -p wowos --features custom-protocol --locked
```

Then look at the result, because none of the above sees a pixel:

- **Interface changes:** look at them on the stage, in light and dark, with the window narrow, and
  with DevTools emulating reduced motion and forced colours. If you changed roles or names, read the
  accessibility tree.
- **Core changes:** the probe prints what the core sees without changing anything:

  ```powershell
  cargo run -p wowos-shell --example probe -- displays
  cargo run -p wowos-shell --example probe -- windows
  cargo run -p wowos-shell --example probe -- apps
  cargo run -p wowos-shell --example probe -- status
  cargo run -p wowos-shell --example probe -- taskbar
  cargo run -p wowos-shell --example probe -- hotkey Alt+Space
  cargo run -p wowos-shell --example probe -- guard <process id>
  ```

  Tests marked `ignored` ask the real Windows something, and most only print counts and times. Run
  the ones for the part you changed, for example
  `cargo test -p wowos-shell files::live -- --ignored --nocapture --test-threads=1`.

- **Together:** run the program with `--report` (a release build with `--safe` too, or it takes your taskbar). To see what its windows draw without capturing
  the rest of your screen, use [tools/capture-windows.ps1](tools/capture-windows.ps1). To drive a
  surface from a script:

  ```powershell
  $env:WOWOS_DRY = 1
  $env:WOWOS_DEVTOOLS_PORT = 9333
  cargo run -p wowos -- --quit-after 60
  # in another terminal
  node tools/drive.mjs 9333 bar "return await window.__TAURI_INTERNALS__.invoke('get_info')"
  ```

- **Cost:** [tools/measure-memory.ps1](tools/measure-memory.ps1) prints the private memory of a
  running WowOS and of its web engine's processes, and with `-Over 15` the processor time both use.
  Measure a release build that has been left alone for a few seconds, started the same way each time, and say
  which: `--safe` has no desk thread and no guard, and costs a little less. The budgets are in
  [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#performance).
- **Network:** WowOS keeps the web engine from contacting anyone (`BROWSER_ARGS` in
  [src-tauri/src/main.rs](src-tauri/src/main.rs)). [tools/watch-network.ps1](tools/watch-network.ps1) starts
  a release build twice with a throwaway profile and lists every connection that the program or the engine
  opens. There should be none. Run it when `BROWSER_ARGS` has changed, and now and then with a new version of
  the engine.

### Changes to taking over the taskbar

Hiding the taskbar, taking the Windows key and reserving screen space (with `--beside` too) can leave
someone's desktop in a bad state if they go wrong, and a release build does all three at a plain start.
So they get more care than the rest.

Before running it, know the way out: `wowos.exe --restore-taskbar`. A development build does none of this
without `--full`. A release build under `WOWOS_PROFILE` leaves the taskbar alone without `--full`, so that
a test of it takes nobody's taskbar by accident; say `--safe` in a test all the same, because room at the
edges is kept in every other mode.

A change in this area is ready when each of the following leaves the taskbar, its auto-hide
setting and the usable screen area exactly as they were:

1. Quit from the logo menu.
2. End `wowos.exe` from Task Manager, once with "End task" and once with "End process tree",
   and once with `taskkill /F /IM wowos.exe` (the guard, `wowos-guard.exe`, restores each time).
3. End the guard first, then `wowos.exe`, then start WowOS again (the start restores).
4. Sign out and back in.
5. Restart Explorer from Task Manager while WowOS runs, then quit WowOS.
6. Switch "Hide the Windows taskbar" off and on in Settings, and the same with Show Windows Taskbar and Hide
   Windows Taskbar in the logo menu.
7. `wowos.exe --restore-taskbar` while WowOS runs, and again when it does not.
8. With the taskbar set to hide automatically beforehand: it must still be set that way afterwards.
9. End the web engine's main process (the `msedgewebview2.exe` that has no `--type=` in its command
   line and names WowOS's folder): the taskbar is back before the message appears.
10. Start a development build with `--full` and the dev server not running: the taskbar is never
    hidden, and no record of it appears.
11. End `wowos.exe` by force after a start with `--beside`, with the taskbar in place, where there is no
    guard: a maximised window has the whole screen again at once.
12. After a start with `--beside`, switch "Hide the Windows taskbar" on in Settings and do nothing: after 20 seconds
    the taskbar is back by itself, the switch is off, and the settings file holds nothing of it.
13. The same, and end `wowos.exe` from Task Manager during the 20 seconds: the taskbar is back (the guard),
    and the next start does not hide it.
14. The same, press Keep, and end `wowos.exe` from Task Manager: the taskbar is back, and the next start
    hides it again until the switch is off.

15. Start a release build with nothing after its name: the taskbar goes once the bar and the dock are there.
16. Start another copy from another folder while one runs: it asks, and with Yes the first gives everything back
    before the second takes anything.
17. Rename `wowos-guard.exe` and start WowOS: the taskbar stays, and Settings says why.

Say in your change which of these you ran and on which Windows build. So far these have been done on a
real desktop, on Windows 11 build 26300: 1, 11, 15, from 2 the end of `wowos.exe` alone and of the whole
process tree, and from 6 the two lines of the logo menu in an earlier form, in which they changed the switch.

### Changes to the wallpaper

Once a design is chosen, WowOS puts a picture on the person's desktop, and once a folder of their own pictures is chosen it has
Windows show them as a slideshow. What was there before is theirs.
The worker (`src-tauri/src/wallpapers.rs`) and the calls that act (`crates/wowos-shell/src/wallpaper_change.rs`)
are held to the rule below, so that a change to them can be tried without touching any desktop.
[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md#the-wallpaper) says how it works.

**A test never changes the real wallpaper.** That holds in four ways, and a change must keep all of them.

1. **The pretend desktop.** Explorer is reached through the trait `Desktop`. In the program it is the real one,
   and in a test it is `Pretend`, a desktop that exists only in memory (`Pretend::new(&[(id, rect)])`; its
   `stage` lists every call that changed something in `done`, and can lag, refuse, ignore a call, list no
   display or hang). Test the worker with the rig in the tests of `wallpapers.rs` (`rig(name, sizes)`), with
   short pauses (`quick()`) and with folders made in the temporary folder, never in the real ones.
2. **The locks.** Safe mode, which is where a development build starts, and a profile folder (`WOWOS_PROFILE`)
   both stop the worker from setting, putting back or even reading anything. A display that comes from
   `WOWOS_DISPLAYS_FILE` is pretend and is never set. `WOWOS_MAY_SET_WALLPAPER=1` opens the first two, in a
   development build only, and `WOWOS_DRY` still wins over it.
3. **The dry switch.** With `WOWOS_DRY=1` the worker still looks at the desktop and draws, but sets nothing,
   starts no slideshow, puts nothing back, keeps no record of what the desktop shows and saves no copy: it writes
   `dry: would set the wallpaper`, `dry: would put back the wallpaper that was there before` and so on to the
   log. The five calls that act (`set_picture`, `set_folder_show`, `put_back`, `save_copy`, `show_in_folder`) are named in a test
   in `commands.rs` that reads every source file and fails when one is called without `dry::would` before it in
   the same function, or is imported and called bare. Add no other call that acts without adding its name there.
4. **The tests that ask the real Windows are ignored.** `the_real_desktop_is_only_read` only reads.
   `the_real_desktop_takes_a_picture_and_gives_the_old_one_back` sets the real wallpaper and does nothing unless
   `WOWOS_MAY_SET_WALLPAPER=1` is set. Neither runs with `cargo test --workspace`.

**To see the page without changing anything**, use the stage: the stand-in core answers the page as the real
worker does, in the same order, and `?wallpaper=other`, `refused`, `safe`, `spotlight`, `kept`, `empty` and `gone` put it in the
states that are hard to reach otherwise (see the table above). **To see what the real program would do**, start
a development build with `WOWOS_DRY=1` and read the log. The program starts in safe mode, which sets nothing,
and the page says so.

**The real desktop.** One real try has been made, on 25 December 2026, on one computer with one display and a
picture as the background: points 1, 3 and 5 of the list below, as far as that computer goes. A plain colour, a
slideshow of Windows' own, Spotlight, several displays, a folder of the person's own pictures shown as a slideshow, a
new picture every day over midnight and the uninstaller's errand have not been tried on a desktop and are held by
tests alone. A script has had the real program draw the designs, and take a folder of pictures, with `WOWOS_DRY=1`
and `WOWOS_CHOOSE`, which touches no desktop. A real try is for a person who agrees to it, on a computer with nothing at stake. Start a
development build with a folder of its own, `WOWOS_PROFILE=<an empty folder>` and `WOWOS_MAY_SET_WALLPAPER=1`,
and without `WOWOS_DISPLAYS_FILE`. Know the way out before you start: the button Put Back the One from Before on
the Wallpaper page, and `wowos.exe --restore-wallpaper` started with the same two variables (it ends with 0, 1
or 2: see [docs/INSTALLER.md](docs/INSTALLER.md)).

A change in this area is ready when each of the following has been seen on a real desktop, and your change says
which, and on which Windows build:

1. A design is chosen, then Put Back the One from Before: the picture that was there is back on every display.
   Repeat with a plain colour, a slideshow and Windows Spotlight as the background before.
2. A design is chosen, WowOS quits and starts again: the picture stays, and is not set again.
3. Dark mode is switched in the Control Hub and in Windows: the picture follows, and a picture that the person
   chose in Windows meanwhile is left alone.
4. Another picture is chosen in Windows while a design is up, and while one is being drawn: it stays, and the
   page says so, until a design is chosen again.
5. A program that moves the picture a little to protect an OLED screen is running: WowOS still knows its
   picture, and putting back brings the person's own.
6. An uninstall with the data deleted, once with the old picture still where it was and once with it deleted: 0
   and 2, as in the installer's list.
7. A folder of the person's own pictures is chosen (Choose Folder on the Wallpaper page): Windows shows them as a slideshow on
   every display, at the pace and in the order that the page says, and the pictures in the folder are as they were. Another
   folder chosen in Windows afterwards is left alone. Put Back the One from Before, and the uninstaller, end the slideshow and
   bring back what was there.
8. "Change it by itself" is set to every day: after midnight a new picture comes, in the same colours, and a picture that
   the person chose in Windows meanwhile is left alone.

## Add a setting, a step of glass, a look or a design

A setting, a step of glass and a look have a table that more than one program reads, and a forgotten line fails a test by name; a
design of the painter has numbers written down in its tests. Each of the lists below is in the order in which the files are best
touched, and ends with the tests that notice.

### A setting

1. **The table.** A line in [crates/wowos-shell/src/settings_table.json](crates/wowos-shell/src/settings_table.json):
   `name` (the dotted name), `type` (`yes`, `word`, `whole`, `number`, `chord`, `list`, `clock`, `pins` or `text`), `default`,
   `words` for a word or a list, `min` and `max` for a number, and `max` for the length of a `text` (only the address of an
   own web search is one). Five more fields are there only when they are needed. The core, the pages and the stand-in all read this file.
   - `"step": 0.25`. A number is brought to the nearest multiple of its step, a half going away from zero (`dock.spacing`,
     `dock.magnifyReach`, and the hue of the wallpaper in tens). In the core `sanitize` does it, with a line for each such
     setting; `steppedTo` in the stand-in reads the step from the table. A slider takes the same step.
   - `"zero": true`, on a `whole`. 0 is allowed outside `min` and `max` and means "as many as fit" (the columns and the rows of
     the App Grid). The page writes it as Automatic.
   - `"reset": false` only for what a reset must leave alone (the pins, what starts at sign-in, the hiding of the taskbar,
     what Search has learned).
   - `"carry": false` for what a settings file must neither save nor load: what reaches outside WowOS or belongs to this
     computer (the apps in the dock, what starts at sign-in, the hiding of the taskbar, the address of an own web search, what
     Search has learned) and everything that changes the picture on the desktop, which is the whole of `wallpaper.*`. A
     setting without it travels in the file to another computer, so ask whether it should.
   - `"colours": {...}`, for words that are colours: the colour of each (only `appearance.accent` has it).
2. **The core.** The field in its group in [crates/wowos-shell/src/model.rs](crates/wowos-shell/src/model.rs), with its
   usual value. A word is an enum whose lower-case names are the words of the table. A number, a list, a chord or a text that
   has to stay inside something is clamped or cleaned in `sanitize` in
   [crates/wowos-shell/src/settings.rs](crates/wowos-shell/src/settings.rs), which every change and every read goes through.
   A new group of settings, and not only a new field, must also be named in `Settings::beside`, `set_beside` and `take_beside`
   (with `_`), which exist so that a field that is kept beside the settings cannot be forgotten.
   If something has to happen when the setting changes, `after_change` in
   [src-tauri/src/commands.rs](src-tauri/src/commands.rs) is the one place for what follows a change.
3. **The pages.** The type in [ui/src/lib/types.ts](ui/src/lib/types.ts) and the usual value in `defaultSettings()` in
   [ui/src/lib/mock/data.ts](ui/src/lib/mock/data.ts). The stand-in core judges, changes and resets by the table.
4. **A place and a row.** A place in `ui/src/lib/settings/places/<page>.ts`, with its words in `ui/src/lib/strings/en/`, and the
   row on the page in `ui/src/surfaces/settings/pages/`. A setting that has no row says why in `noRow` of `places.ts`. A page
   that is new needs the sentence `settings.wasReset.<id>` too. The
   [README of the Settings window](ui/src/surfaces/settings/README.md) has the rest, under "Adding a page" and "A place". Reset This
   Page resets the settings that have a place on the page, so the place decides which page resets it. A setting with no row that
   belongs to a page anyway is named under that page in `ALSO` of `ui/src/lib/settings/reset.ts`, and a row that is no setting
   (the four cards of the look of the dock set five at once) is a place with a name that is none in the table.
5. **A row that cannot be used.** A row that is there and means nothing while another setting is as it is (the distance of
   the dock from the edge while the panel is on the edge) gives `off` in its place: a function of the state that returns the key of a
   text that says why, and nothing when the row can be used. The row is dimmed, its control is off, and the reason takes the
   place of its note. The reason says what to choose or switch on. `places.test.ts` keeps a list, `dimmedBy`, with each row that
   has `off` and the state that dims it and the one that lifts it: add the row there.
6. **The words.** Texts of the Settings window that no other window shows go in the table of their page among the eight below
   `ui/src/lib/strings/en/` that only Settings loads (`strings/settings.ts` adds them), and the others in `en.ts` (which holds
   `en/hub.ts`). `tables.test.ts` fails when a key is in two tables, or when another window asks for a text that only Settings
   carries.

The tests that notice a forgotten one: the table tests in `settings.rs`
(`every_setting_has_a_line_in_the_table_and_every_line_a_setting_with_the_same_default`,
`the_words_of_the_table_are_the_words_of_the_types_and_a_list_has_the_words_of_its_constant`, `the_table_is_read_and_every_name_is_there_once`,
which also holds `step` and `zero` to their kinds, and the ones about what a reset leaves out and what a refusal says);
"the table and the stand-in" in [ui/src/lib/mock/core.settings.test.ts](ui/src/lib/mock/core.settings.test.ts); and "has a place
for every setting, unless the setting has no row for a reason" and "a row that cannot be used now says why" in
[ui/src/lib/settings/places.test.ts](ui/src/lib/settings/places.test.ts). Two tests in `settings.rs` fix which settings a reset
and a settings file leave alone: `only_the_pins_what_starts_at_sign_in_and_what_search_has_learned_are_left_out_of_a_reset`
and `a_loaded_settings_file_brings_nothing_that_reaches_outside_the_program_or_changes_the_picture_on_the_desktop`. The second
counts the names of `wallpaper.*`, so a new setting of the wallpaper fails it until someone has said whether the file may carry
it. If your setting is one of them, change those lists on purpose.

**Rules that are more than a range** exist in two languages, and a table of cases holds both to one answer. Each file below
is in `crates/wowos-shell/src/`, read by a test in Rust and one in TypeScript, and a rule is not changed without its file:

| File | The rule | Rust | TypeScript |
|---|---|---|---|
| `dock_metrics_cases.json` | The sizes of the dock, and so of its window and of the room kept free for it, from the shelf, the gap to the edge, the icon size, the magnification and the edge. The depth of the window is a multiple of 8 CSS pixels, so that it is a whole number of pixels at 187.5 %. | `dock_metrics.rs` | `ui/src/lib/dock/metrics.ts` |
| `search_box_cases.json` | The box and the window of Search on a display, from its size, its place, the rows and the look. | `layout::search_box` in `layout.rs` | `ui/src/lib/search/box.ts` |
| `web_address_cases.json` | Which address may be the own web search: its host, its port (1 to 65535), where `%s` stands, and its percent signs. | `web_address_fits` in `settings.rs` | `webAddressFits` in `ui/src/lib/search/engines.ts` |
| `dock_reorder_cases.json`, `glass_steps.json`, `glass_limit_cases.json`, `glass_around_cases.json` | Reordering the dock, the steps of the glass, the limit that keeps text readable and the colour around something very bright (see "Rules for a change"). | `dock_model.rs`, `glass_steps.rs`, `glass_around.rs` | `dock/reorder.ts`, `glass/limit.ts`, `glass/steps.ts`, `glass/around.ts` |

### A step of glass

The steps are `clear`, `thin`, `standard`, `dense` and `solid`. `solid` has no tint and no picture, so it is not in the
table of steps. To add one:

1. The word in `GlassStep` and `StripGlass` in `model.rs`, and in `GlassStep` and `StripGlass` in `ui/src/lib/types.ts`, and in the
   words of `appearance.glass`, `bar.glass` and `dock.glass` in the settings table (and the lists in `mockGlass()` of
   `mock/data.ts`, which read the stage's `?glass=`).
2. The table of steps, [crates/wowos-shell/src/glass_steps.json](crates/wowos-shell/src/glass_steps.json): a pair `[alpha, hold]`
   for the step in every one of its lines (kind, scheme and surface), `alpha` being the part of the glass that is tint and
   `hold` the grey that the finished glass is kept to, or `null` for none. In `glass_steps.rs` the list `STEPS` and the arrays of `Table`,
   which have one place for each step.
3. A name for it, `settings.glass.<word>` in `ui/src/lib/strings/en/settings.ts`, a place in the list `steps` of
   `ui/src/lib/settings/places/appearance.ts`, and room in the row of cards on the Appearance page (`across={5}`).
4. If the limit itself changes, `ui/src/lib/glass/limit_cases.py` writes `glass_limit_cases.json`, which both
   `glass_steps.rs` and `glass/limit.ts` are tested against. Run it and commit the file. `around_cases.py` beside it writes
   `glass_around_cases.json`, for something very bright behind dark glass; give it that file's path.

The tests that notice: `the_table_is_whole_and_todays_glass_is_never_held` (it also counts the held rows, so that number is
written again) in `glass_steps.rs`; `steps.test.ts`; and `ui/src/app.glass-contrast.test.ts`, which goes through every step of
the table and fails by name for one that does not keep text readable (text 4.5 to 1, marks 3 to 1). Frosted glass at `standard` and
`dense` has no hold, and a test insists that it stays as it was.

### A look for the Control Hub

The hub is one model drawn by a file for each look, inside a frame that is the same for every look. What is shown, in which
order and in which words is in [ui/src/lib/hub.ts](ui/src/lib/hub.ts), what a press does is the class in
[ui/src/lib/hub-state.svelte.ts](ui/src/lib/hub-state.svelte.ts), and what a control says to a screen reader is a shared
control in [ui/src/surfaces/panel/hub](ui/src/surfaces/panel/hub). A look only arranges them. Its
[README](ui/src/surfaces/panel/hub/README.md) has the props, every control with an example, and the rules of the frame.

1. **The word.** In `hub.look` of the settings table, in `HubLook` of `model.rs` and of `ui/src/lib/types.ts`, and as a line
   of `LOOKS` in `ui/src/lib/hub.ts` (the width of the panel, the radius of its corners, the padding and the gap). A test
   holds the keys of `LOOKS` to the words of the table, in order.
2. **The file.** `ui/src/surfaces/panel/hub/<Name>.svelte`, the word with a capital, taking `{ hub, blocks, liquid }: LookProps`.
   It draws each block with `{#each blocks as block ...}`, all four kinds of block, and must not contain `invoke(`: the class
   of the hub is the only thing that calls the core. A piece of glass is `{@attach liquid ? piece() : undefined}`. Its rules
   begin at `:global([data-look='<word>'])`, and it writes the keyboard ring again for `forced-colors`. What it draws
   stands in the file in the order that it is seen, with no `order` and no reversed direction, since Tab and a screen
   reader go through the file and not through the picture. A look that arranges
   what it draws by rules that can be tested puts them in `ui/src/lib/` as `hub-board.ts` does.
3. **The name for the frame.** The frame finds the other looks by name with one `import.meta.glob` pattern in
   [ui/src/surfaces/panel/Hub.svelte](ui/src/surfaces/panel/Hub.svelte). Add the new name there, and to the test that pins the pattern.
   A look whose file is missing is drawn as Tiles.
4. **What the Today tab asks of a look.** With `hub.today` set to `tab` the frame draws two tabs, Controls and Today, above
   the look, and the calendar in its place while Today shows. A look knows nothing of them and does not draw them. The
   panel follows the size of what is drawn, up to 620 pixels (`HIGHEST`) and, with the tabs, 30 more (`TABS_HIGH`) and one
   `padding` of the look (`LOOKS` in `hub.ts`). The corners of the tabs and the rules of the calendar follow the look by
   `data-look`, in `Tabs.svelte` and `Calendar.svelte` (a look that is rounder or tighter than Tiles has an arm there, as
   List and Board have). The rules of a look are global, so the class names of the tabs and the calendar must not be ones
   that a look uses: `hub-day.test.ts` reads every look and fails when one is shared. A press on a tab tells the core with
   `panel_page`, which tells the menu bar (the event `panel://page`), so that the symbol or the clock of the page that shows
   is the one that is lit.
5. **The small picture.** The cards of the page Control Hub in Settings show the look drawn with what is switched on. Give the
   look a drawing in `drawingsOf` in `ui/src/lib/hub-picture.ts`; it takes the tabs (`withTabs`) too. `?today=tab` on the stage
   shows the tabs without the Settings window.

The tests that notice: "the table of looks" in `ui/src/lib/hub.test.ts`, and "the looks and the controls" and "the frame" in
`ui/src/surfaces/panel/hub.test.ts`, which read every look file; `ui/src/surfaces/panel/hub-looks.test.ts`, which fails
for one of the four looks with `order` or a reversed direction (add a new look to it); and
`ui/src/surfaces/panel/hub-day.test.ts`, which draws every look with and without the tabs.

### A look for the dock

The four looks of the dock (Shelf, Capsule, Ledge, Bare) live in the pages only. The core knows no look: a look is a set of
values for five settings of `dock.` (`shelf`, `edgeGap`, `roundness`, `spacing` and `glass`) that one card writes together, in
one `change_settings`, so that Windows lays its windows out once. They are in
[ui/src/lib/dock/looks.ts](ui/src/lib/dock/looks.ts).

1. **The values.** A name in `LOOK_NAMES` and a line in `LOOKS`, with all five. Every value must be one that the table takes
   (a word of its words, a number in its range and on its step), and no two looks may have the same five, since the card
   that is chosen is the one whose values the dock has. A person who moves one of the five is on no look.
2. **The card.** `settings.dockLook.<name>` and `settings.dockLook.<name>.say` (what a screen reader says, since the picture
   is not read) in `ui/src/lib/strings/en/dock.ts`. The cards are on the Dock page, drawn by `art/DockSample.svelte` with
   the `look` of the card. The row `dock.look` is a place that is no setting.
3. **A shelf that no look has yet.** `dock.shelf` has `free`, `edge` and `none`, drawn by
   `ui/src/surfaces/dock/Shelf.svelte`; a new word is a new value of a setting (see "A setting"). The size of the dock
   window and the room kept free for it follow from the shelf and the gap, so also change `dock_metrics_cases.json` and the
   two programs that read it.

The tests that notice: `ui/src/lib/dock/looks.test.ts` (the values against the table, and that no two looks are alike),
`ui/src/lib/dock/metrics.test.ts` (the sizes) and `ui/src/lib/settings/places.test.ts` (the texts of the row).

### A style

A style is a name for a whole set of settings that the page Appearance writes with one click and one Undo. It is in
[ui/src/lib/settings/styles.ts](ui/src/lib/settings/styles.ts); the core knows the kind of Undo (`undo: 'style'`) and nothing of what a
style holds. Six are there: As It Comes (the usual values of the
table), Clear Day, Ink, Paper, Quiet and Large.

1. **The list.** A style names only what it wants to be other than the usual; every other setting of `LISTED` (21 of them: the glass,
   the colours, the menu bar, the Control Hub and the dock, and not the position of the dock, its apps, the keys, the network, the web
   address or what starts with Windows) gets the usual value of the table. So one style never leaves a trace of the one before it.
   A setting that a style may set is added to `LISTED`, which changes every style, and a test holds the count.
2. **Its picture.** `picture` is the wallpaper the style is drawn in, or `null` (Large). It is written only when the person has ticked
   "Also change the wallpaper" (`WALLPAPER_LISTED`: source, design, colours, scheme and hue), and the tick starts off. A design that is
   not offered is replaced by the first one that is (`designFor`), so a style can be written for a design that waits (Clear Day and Ink were).
3. **The card.** `settings.style.<name>` and `settings.style.<name>.say` in `ui/src/lib/strings/en/styles.ts`, and a small desktop for the
   card in `styleMini` in `ui/src/lib/settings/mini-of.ts`. The card is drawn on the scene that the style is made for (a day, a
   night, or the page's own), whether or not the tick for the wallpaper is set.
4. **The count.** A click is one `change_settings` with `undo: 'style'`, and a command takes at most 64 changes (`MOST_CHANGES`);
   21 and 5 are well inside it.

The tests that notice: `ui/src/lib/settings/styles.test.ts` (every value is the table's, no style holds anything of the person's own,
no two styles are the same) and `ui/src/surfaces/settings/pages/styles.test.ts` (what a click sends, the Undo).

### A design for the painter

[crates/wowos-paint](crates/wowos-paint) has no dependencies, and a design must keep it so. Its pictures are held to numbers,
so that the same order gives the same bytes on every computer: use only what `maths.rs` offers for sines, powers and roots,
because the standard library's differ between systems.

1. `Design` in `order.rs`: the new design with the next number. **Never renumber**: the number is part of
   `Order::key`, which is meant to be a file name. Add it to `Design::ALL` and `word`.
2. `palettes.rs`: its sets of colours (the first is the one that it falls back to), each with a light and a dark list; `sets()`
   and `disc()`, which says which five colours stand for it on a small disc.
3. `designs/<name>.rs`: a scene that says what colour a place has (`Scene`), and one more arm in `designs/mod.rs`. Places are
   counted in units of the shorter side of the picture from its middle, so that the design looks the same at every size. Take
   its colours from the set that the scene is given: the hue of the wallpaper turns the colours of the set round the colour wheel
   before the scene sees them (`designs/mod.rs`), and a colour written into the design itself does not turn with them. Look at
   the design on a sheet, in light and in dark, with several seeds, and with a hue:
   `cargo run --release -p wowos-paint --example sheet -- <folder> 1920 1200 <name> [seeds] [hue]` draws PNG files into a folder,
   and `sheet <folder> contact <cell width> <columns> <name> [seeds] [hue]` puts the seeds side by side in one picture
   (the comment at the head of `examples/sheet.rs` has the rest, and `sheet time` measures).
4. **Raise `VERSION` in `order.rs` only if a formula that already exists changes what it draws**, and then every key changes. Adding a design does not.
5. The numbers in [crates/wowos-paint/tests/painter.rs](crates/wowos-paint/tests/painter.rs): `PICTURES` (one digest for each design, set and
   mode; the test prints the new table), `WRITTEN_FOR` if the version was raised, the keys, the table of designs and sets in
   `designs_say_what_there_is`, and `SHOWN` (pictures that were looked at and approved, at large sizes). Two tests judge
   every design without a number of its own: a turn of the hue keeps the brightness of a picture and a whole turn changes
   nothing, and the strips that lie behind the menu bar and the dock are never in the band of brightness where the colour of
   the text is kept as it was and not chosen anew (0.54 to 0.62 in `glass.rs`; the test keeps clear of 0.52 to 0.64).
6. The words in the settings table (`wallpaper.design`, and `wallpaper.palette` for a new set of colours) and the types that they are
   held to in `model.rs` (`WallpaperDesign`, `WallpaperPalette`), and the stand-in's list `mockDesigns()` in `ui/src/lib/mock/wallpaper.ts`,
   which a test holds to `palettes.rs` and `order.rs` by reading those two files.

A design that nobody has judged yet, or that does not please the eye on the sheet, can be built and kept out of what is
offered. Put it in `WAITING` in `palettes.rs`, which `designs()` turns into `offered: false`, and in the `waiting` list of
the test `designs_say_what_there_is` in `tests/painter.rs`, which also holds the table of designs and their sets. A waiting
design is still drawn and tested, and is in the settings table and in `mockDesigns()`; only the Wallpaper page does not show
it. None is waiting now. To look at one on the page, start a development build with `WOWOS_ALL_DESIGNS=1`, or the stage with
`?designs=all`. When a person has judged a design and wants it, take it out of the lists.

## Rules for a change

**Safety**

- **The desktop stays recoverable.** Whatever WowOS changes that belongs to the person, it records first. The
taskbar and the screen space are given back on every way out. The wallpaper is the exception: the picture stays
when WowOS ends, and is put back when the person asks, and by the uninstaller.
- **A test never changes the real wallpaper** ([how](#changes-to-the-wallpaper)).
- **Nothing in other programs.** No code loaded into Explorer or apps, no patching, no
  administrator rights.
- **A page is not trusted.** A command that takes a window number resolves it with `tracked()`, and
  a number that is not listed does nothing. A command that takes an app id reaches the check in
  `start()` or makes its own. A key shortcut a menu sends has to be on `control::MENU_CHORDS`; a test
  reads the menus and fails until it is. A page never sends a path, and is told only the name of a folder that was chosen.
- **A command that acts outside WowOS's own windows asks `dry::would` first.** A test reads the code
  and fails until it does. So does the writing of a file that is the person's own and not the profile's: what Search has
  learned (`used.json`) and the folder chosen for the wallpaper.
- **A window that has the person choose a file or a folder is shown from one place**, `settings_file::ask`. A dry
  run shows none and answers "cancelled", and a development build lets `WOWOS_CHOOSE` answer. A test reads the code and
  fails for a call of `folders::choose(` anywhere else.
- **Names stay out of the log**: of apps, windows, files, folders, networks, and what people search for. Log
  counts, kinds and times. What Search learns keeps no more than the id of a known app, of one of the dock's three
  places, of a page of Windows Settings or of an action, and never a file, a window, a sum or what was typed.

**Waiting**

- **The interface never waits.** Anything that may be slow (Explorer, other apps' windows, disk,
  icons, a network place) runs off the interface thread. Do not create a window from a synchronous
  command.
- **A worker does not wait either.** A command whose body can wait on another program hands the
  wait to a thread of its own, with a limit on how many there can be (`hand_over`, `opener`), or to
  the blocking pool (`blocking`).
- **No lock is held** while calling Windows, placing a window or telling a page something.

**Structure**

- **After a surface's window is adopted, move, show and hide it only through
  `wowos_shell::surface`.** The windowing library rewrites a window's styles whenever it is asked
  to show, hide or re-order one, which undoes the styles that make a surface a surface.
- **Windows code lives in `crates/wowos-shell`**, which must not depend on Tauri or anything
  web. Interface code talks to the core only through `ui/src/lib/bridge`.
- **Every `unsafe` block says why it is sound** in a `// SAFETY:` comment.
- **The rules for reordering the dock exist twice**, in `dock_model::reorder` and in
  [ui/src/lib/dock/reorder.ts](ui/src/lib/dock/reorder.ts), and are tested against one table,
  `crates/wowos-shell/src/dock_reorder_cases.json`. Change all three. The folders that are kept in the
  dock are placed by `folders::with` and `folders::moved` in the core, and by `planDrop` and
  `folderPlace` in that file and `foldersWith` in the stand-in. The table does not hold those.
- **The table of settings, the limit of the glass and a few sums exist in both languages too.** Every setting has a line in
  `crates/wowos-shell/src/settings_table.json`, which the core, the pages and the stand-in all read; the glass has
  `glass_steps.json`, `glass_limit_cases.json` and `glass_around_cases.json` beside `glass_steps.rs`, `glass_around.rs` and
  `ui/src/lib/glass/limit.ts` and `around.ts`; the sizes of the dock,
  the box of Search and the rule for an own web address have `dock_metrics_cases.json`, `search_box_cases.json` and
  `web_address_cases.json`. Tests in both languages fail by name when one side moves without the other
  ([how to add to them](#add-a-setting-a-step-of-glass-a-look-or-a-design)).

**Interface**

- **Text shown to people goes in [ui/src/lib/strings/en.ts](ui/src/lib/strings/en.ts)**, in
  plain words. Tell the person what happened and what they can do. Words that only the Settings window shows go in the eight
  tables below `ui/src/lib/strings/en/` that only that window loads ([how](#a-setting), step 6).
- **A state is in the name as well as in a colour or shape**, so that a screen reader says it.
- **A button in the bar or the dock answers a click without a pointer too** (`detail` is 0), which is
  how assistive tools press it. The bar and the dock never take the keyboard, so whatever they offer
  has to be reachable from Search as well. That is a rule, and not yet so everywhere: New Window, Show All
  Windows of one app, Force Quit, moving an icon in the dock, taking a folder out of the dock, Keep on Top
  and Hide Others are only in the menus of the bar and the dock (`appCommands` in `search/sources.ts`).
- **Colours are tokens in [ui/src/app.css](ui/src/app.css)**, and a test holds each text pair to its
  contrast. Red text uses `--danger-text`; `--danger` is a fill. In a `forced-colors` block, whatever
  shows the current item by a shadow or a tint needs an outline, and the keyboard ring has to be
  written after it. So does every button that has an edge of its own there: a rule with a class beats
  the ring that every button has. `ui/src/surfaces/contrast-ring.test.ts` reads the styles of every
  surface but the dock, its previews and Quick Preview, and fails for a button that has the edge and not the ring.
- **Nothing sticks in the Settings window.** No part of it uses `position: sticky` or `fixed`, and no part of
  a page has a scroll box of its own, since either hides the control that has the keyboard
  (`ui/src/surfaces/settings/settings.test.ts`; the
  [README of the window](ui/src/surfaces/settings/README.md#nothing-sticks) has the reason).

**Everything**

- **Original work only.** Do not copy code, artwork, sounds, wallpapers or text from other
  shells or from Apple or Microsoft products, and do not bundle fonts. Several familiar feature
  names are Apple trademarks; use the names in the architecture document instead. Anything you
  add that you did not make yourself goes in [docs/ASSETS.md](docs/ASSETS.md) with its author and
  licence, and its licence must allow it. A new Rust crate or npm package also changes the generated
  licence list: run `node tools/licences.mjs --check` and fix what it reports.
- **Comments say why, not what.** Write them for someone reading the file for the first time.

## Make an installer

`npm run installer` packs an existing release build into a setup file. How, what the setup file does,
and how to try it safely is in [docs/INSTALLER.md](docs/INSTALLER.md). Nobody has run one yet.

## Third-party licences

`THIRD-PARTY-LICENSES.txt` lists every package, and the parts of the Rust toolchain, the mingw-w64
runtime, the WebView2 loader and the installer, that end up in the program or its setup file, with
their licence texts. It is generated and not kept in the repository; the installer puts it beside
`wowos.exe`.

```powershell
npm ci
npm run licences                      # writes THIRD-PARTY-LICENSES.txt
node tools/licences.mjs --check       # does everything except write the file; CI runs this
```

It reads the Rust standard library's notices from the installed toolchain and the interface packages
from `node_modules`, so it needs both. The list depends on the toolchain: a plain run stops when
`target/release/wowos.exe` was built by another one. The plain `x86_64-pc-windows-gnu` target is
refused, because nobody has looked at the runtime it links in.

**With Rust 1.101.0 the check fails**, and with 1.100.1 it passes. The notices page of 1.101.0 lists 90
more packages than the one before, and two of them, `rug` and `gmp-mpfr-sys`, are under the LGPL. The tool
judges every licence the page names, so it stops. Neither package is among the files of the standard
library that 1.101.0 installs for `x86_64-pc-windows-msvc` (its 21 libraries were listed on 26 December
2026; the llvm-mingw target was not looked at), so a program built with Microsoft's tools does not contain
them; they look like tools the Rust project tests its own number code with. What is
still open is how the tool should tell such an entry from one that is linked in: that is a decision
about the check and it has not been made. Until then, build what you hand out with 1.100.1, which is
also what the checks on GitHub use.

The check fails on a licence that is missing, unrecognised or copyleft, on one with weak terms (MPL,
EPL, CDDL) that nobody has accepted, on a second licence file inside a package that nobody has decided
about, and on a pinned file that is not the one the tool knows. Each message names the thing and says
what to look at. Then edit the table it points to, at the top of
[tools/licences.mjs](tools/licences.mjs):

| The message is about | Table |
|---|---|
| a licence text the package does not ship | `SUPPLIED_TEXTS` |
| a crate that declares no licence (key it `name@version`) | `CRATE_OVERRIDES` |
| a second licence file inside a package | `NESTED_TEXTS` |
| a licence with weak terms, or a special notice | `ACCEPTED_REVIEW`: the owner's decision. The entries so far are a first reading. |
| the WebView2 loader, the Vite licence, the mingw-w64 notices, the NSIS plug-in | `LOADERS`, `NPM_EXTRA`, `MINGW_RUNTIME`, `INSTALLER_PARTS`: read the new text first, then change the pin and the file in `src-tauri/installer/notices` |

Never accept a licence you have not read.

## Continuous integration

[.github/workflows/ci.yml](.github/workflows/ci.yml) runs the checks above on a Windows machine owned
by GitHub, on every push to `main` and every pull request. It publishes nothing, signs nothing and uses
no secrets. It uses Microsoft's C++ Build Tools, while the project is otherwise built with llvm-mingw: if a run
fails for a reason that has nothing to do with your change, that is the
first place to look. It does not cover the llvm-mingw route, the release profile or linking, so a change
to the build settings needs a local release build as well.

It runs with one named release of Rust (`RUST_RELEASE` in the workflow), not with the newest, because the
licence check reads that release's notices: see [above](#third-party-licences) for what 1.101.0 changed.

Two things that only show there, both met on its first day: the account's temp folder has a short name
(`C:\Users\RUNNER~1\...`), while Windows answers with long names, so a test that hands a file of its own to
the Shell and compares the path that comes back spells its folder out first (`util::written_out`); and
the machine is Windows Server, not Windows 11.

The actions it uses are pinned to a full commit, so a moved tag cannot run other code.
[.github/dependabot.yml](.github/dependabot.yml) proposes newer ones once a week. Read what changed
before you merge one.

## Reporting a problem

[Open an issue](https://github.com/prateeekranga/WowOS/issues/new/choose); the form asks for what follows.
Include your Windows version and build (run `winver`), how you started WowOS, and the log from
`%LOCALAPPDATA%\WowOS\logs\wowos.log` (Settings, About, Log folder; in `%LOCALAPPDATA%\Oriel\logs` if you used
the program while it was called Oriel). The log is written without the
names of your apps, windows and files, but read it before you share it.

If the taskbar is hidden and you want it back first: `wowos.exe --restore-taskbar`
([Getting the taskbar back](README.md#getting-the-taskbar-back)).
