# The installer

How to make WowOS's setup file, what it does to a computer, and how to try it safely.

**Nobody has run the installer or the uninstaller yet.** The setup file is built, and everything below
comes from the code. Use a virtual machine or a spare Windows account the first time, and follow
[Trying it for the first time](#trying-it-for-the-first-time).

## Make a setup file

Build the program first, in the terminal you will use for the installer:

```powershell
npm run release
npm run installer
```

The last command packs the build that is there. It compiles nothing, and prints where the setup file
is (`target\release\bundle\nsis\WowOS_<version>_x64-setup.exe`), its size and its SHA-256. The file
is not signed.

It refuses a build that does not match the sources, or that gives away who made it, and lists every
problem it found:

| It says | Because |
|---|---|
| the program does not contain the current pages | it was built without `--features wowos/custom-protocol`, or before the last `npm run build` |
| the pages are older than their sources | `npm run build` has not been run since a change under `ui\`, in `package.json`, or in one of the two tables in `crates\wowos-shell\src` that the pages read (`settings_table.json`, `glass_steps.json`) |
| a program is older than a file it was built from | it has not been built since a change |
| a program contains the name of a folder | it was built with `cargo build` alone. The folder is on the computer that built it, and usually gives away the Windows user name |
| the toolchain does not fit the program | this terminal is not set up like the one the program was built in, so the licence list would be wrong |

Running `npm run release` again clears all of these but the last.

`npm run installer -- -AllowStale` packs an old build anyway. That is for looking at the installer
itself. Do not give such a file to anyone.

What the script does, step by step, is at the top of
[tools/make-installer.ps1](../tools/make-installer.ps1). The first run downloads the NSIS toolset,
checked against a hash, into `%LOCALAPPDATA%\tauri`. Nothing is installed.

## What it does to a computer

**It installs for one person.** The program goes to `%LOCALAPPDATA%\WowOS` unless another folder is
chosen. No administrator rights are asked for. WowOS appears in Settings, Apps, Installed apps, and is
removed there.

**A running WowOS is asked to quit first.** Before anything is replaced or removed, the installer and
the uninstaller run `wowos.exe --quit`. It does the same as Quit in the logo menu, so the taskbar and the
room kept at the edges of the screen are given back. Only the copy that runs from the install folder is
asked. If it has not ended after 20 seconds, it is ended by force a little later. One thing can take
longer: files dropped on Downloads or on a folder kept in the dock that are still being copied, which
WowOS finishes before it ends. Let such a copy finish before you run the setup program, or it is cut off.

**Then they make sure of the taskbar.** While WowOS has the Windows taskbar hidden, it keeps a note in
`%LOCALAPPDATA%\WowOS\taskbar-hidden.json`. If that note is still there they run
`wowos.exe --restore-taskbar`, wait until the note is gone, and only then end what still runs from the
install folder.

If the taskbar cannot be given back, they say so, name the file, and offer Retry or Cancel. Cancel
changes nothing, but WowOS has already been asked to quit: start it again to go on using it.

If the note is there but `wowos.exe` is gone, nothing can give the taskbar back. The uninstaller says
so, and keeps the note and the entry that restores the taskbar at the next sign-in, even when you ask
for your data to be deleted. Signing out or restarting Explorer shows the taskbar again. It may still
hide automatically: that is a switch in Settings, Personalization, Taskbar, Taskbar behaviors.

**Then the desktop picture, when the data is to go.** WowOS changes the desktop picture only after you
have chosen a design on its Wallpaper page (a style put on with "Also change the wallpaper" ticked does the same), or a
folder of your own pictures to be shown as a slideshow. It then keeps what was there before (a picture, a colour,
Spotlight or a slideshow of Windows' own), and a note of it, in `%LOCALAPPDATA%\WowOS` (`wallpaper.json` and the folder
`wallpapers`). If the uninstaller is about to delete the data (the box is ticked, or `/DELETEAPPDATA` is given, and it is
not an update), it first runs `wowos.exe --restore-wallpaper`, which has no window, and waits for it for up to 45
seconds. The errand puts the old picture or slideshow back where WowOS's picture is shown, and it ends the slideshow of
your folder if WowOS started it and you have not changed it to another folder in Windows since. The pictures in your
folder are never touched. The picture that WowOS drew, or the slideshow, stays on the desktop while the errand works. If
the data is kept, the desktop is not touched: the way back is still in the data. The errand ends with one of three
outcomes:

- **0.** Nothing was owed, or the old picture is back, and no picture of yours is left only with WowOS.
  The data is deleted with the rest, and nothing is said about the desktop.
- **2.** The old picture is back, and a picture that was left only with WowOS (its own file was gone, or
  had changed) is now in the folder `WowOS` of your Pictures folder, as `Wallpaper from before`. The
  data is deleted, and a message says where that picture is. A display that was showing that copy now
  shows the saved file, so that the folder can go.
- **Anything else** (1, or no answer in 45 seconds, or no `wowos.exe` to ask while there is a note or a
  copy of the old picture): the old picture could not be put back now, for example because Explorer did
  not answer. The settings, the log and the web engine data are deleted, and so are `used.json` (what
  Search has learned) and `wallpaper-pictures.json` (the folder chosen for the slideshow). But the note
  `wallpaper.json` and the folder `wallpapers`, which holds the copy in the folders whose names begin with
  `before`, are kept. The uninstaller says where they are, and that the old picture can be chosen in Windows
  Settings, Personalization, Background, and the folder deleted by hand when it is not needed. The same is
  deleted when the taskbar's note is kept (see above): that note stays, with `wallpaper.json` and `wallpapers`
  if they are there, and the message about it ends by saying that other files of WowOS's in the same folder
  may still be there.

Messages are shown unless the uninstaller runs silently or passively.

**Upgrading.** Run the new setup file over the old one. A running WowOS is ended. It starts again only
if "Run WowOS" is ticked on the last page, and then with no options, so in the taskbar's place unless you
have switched that off. Opening WowOS at
sign-in is kept as it was, with any options you added to that entry.

**Uninstalling.** Your settings (`%APPDATA%\WowOS`) and the log, the web engine data, what Search has
learned and the folder chosen for the wallpaper slideshow (`%LOCALAPPDATA%\WowOS`) are kept, unless you
tick "Delete the application data" on the confirmation page. If a file in those folders is still open,
the uninstaller tries for about five seconds and then names the folders that are left. With the box
ticked, the desktop picture is put back first (see above).

## If your folders are still named Oriel

WowOS was called Oriel up to version 0.3.2. If you ran it then, its settings are in `%APPDATA%\Oriel`, and its notes
(that the taskbar is hidden, and what your desktop showed before), its log and the web engine's data are in
`%LOCALAPPDATA%\Oriel`. WowOS goes on using those two folders for as long as they are there, installed or not.

The setup file and the uninstaller do not know them. They look in `%APPDATA%\WowOS` and `%LOCALAPPDATA%\WowOS`
only, so for you:

- **They do not see the note that the taskbar is hidden.** They still ask a running WowOS to quit, which gives the
  taskbar back. What they cannot do is check that it worked and stop if it did not. Quit WowOS yourself before you
  install over it or uninstall, and see that the taskbar is there. `wowos.exe --restore-taskbar` brings it back.
- **"Delete the application data" does not put your old desktop picture back, and leaves the two folders Oriel where
  they are.** Put the picture back yourself first (Settings, Wallpaper, Put Back the One from Before), uninstall, and
  then delete the two folders by hand.

Nobody has tried either of these. A way around both is to change over before you install: quit every copy, make sure
the desktop does not show one of WowOS's own pictures (Put Back the One from Before does that), and rename both
folders from Oriel to WowOS. That has not been tried either.

## Options for scripts

| Setup file | |
|---|---|
| `/S` | Silent. |
| `/P` | Passive: shows progress and asks nothing, unless the Windows taskbar cannot be given back. |
| `/R` | After a silent or passive install, start WowOS. |
| `/ARGS "--beside"` | With `/R`: start it with these options. A space after `/ARGS`, not `=`. |
| `/NS` | No desktop shortcut. A silent or passive install makes one otherwise. |
| `/D=C:\Folder` | The install folder. It must be the last option, without quotes. |

For example: `WowOS_0.4.0_x64-setup.exe /S /R /ARGS "--beside" /NS`.

The uninstaller takes `/S`, and `/DELETEAPPDATA` to delete the settings, the log, the web engine data
and the rest of WowOS's data (what must stay is told above), after the desktop picture has been put back.

Exit code 2 means that the run stopped before it changed anything. A script gets it from the setup
file. `uninstall.exe` copies itself to a temporary folder and returns 0 at once, so it gives the code
only when it is started as `uninstall.exe /S _?=<install folder>`. Started that way it cannot delete
itself or its folder; the script has to. It also takes such a run for the first half of an update, and
leaves two entries in the registry of the person who runs it: WowOS's start at sign-in, if that was on
(the value `WowOS` in `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`), and the setup program's
note of where WowOS was (`HKCU\Software\wowos\WowOS`). A script that wants WowOS gone deletes both.

## Trying it for the first time

Use a Windows 11 virtual machine with a snapshot, or at least a spare local account: everything here
belongs to one user. Know the ways out before you start:

- `"%LOCALAPPDATA%\WowOS\wowos.exe" --restore-taskbar`, with the folder you installed to;
- Task Manager (`Ctrl+Shift+Esc`), Run new task, `explorer.exe`;
- the snapshot.

Windows will warn about an unsigned file. Compare its SHA-256 with the one the script printed.

Look at the following before and after each step. All of it only reads, and "not found" from
`reg query` is an answer.

```powershell
Get-Process wowos, wowos-guard -ErrorAction SilentlyContinue | Select-Object Id, ProcessName, Path
Get-CimInstance Win32_Process -Filter "Name = 'msedgewebview2.exe'" | Where-Object CommandLine -like '*WowOS*' | Select-Object ProcessId
reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Run /v WowOS
reg query HKCU\Software\Microsoft\Windows\CurrentVersion\RunOnce /v WowOSRestoreTaskbar
reg query HKCU\Software\wowos\WowOS
reg query HKCU\Software\Microsoft\Windows\CurrentVersion\Uninstall\WowOS
Test-Path "$env:LOCALAPPDATA\WowOS\taskbar-hidden.json"
Get-ChildItem "$env:APPDATA\WowOS", "$env:LOCALAPPDATA\WowOS" -ErrorAction SilentlyContinue | Select-Object FullName
```

Look with your eyes as well: is the taskbar showing, and is "Automatically hide the taskbar" as it was?

### 1. Fresh install, with the pages

There is no administrator prompt, the folder offered is `%LOCALAPPDATA%\WowOS`, and the list of steps
says nothing about the taskbar. Afterwards the folder holds `wowos.exe`, `wowos-guard.exe`,
`THIRD-PARTY-LICENSES.txt` and `uninstall.exe`, and `WebView2Loader.dll` if the program was built
without Microsoft's tools. There is an entry in Settings, Apps. There is no Run value, no RunOnce value
and no note.

### 2. Start it in each mode

From a terminal in the install folder:

- `wowos.exe`: the taskbar hides, the note and the RunOnce value exist, `wowos-guard.exe` runs, and a
  maximised window ends below the bar and above the dock. At the very first start a short welcome opens in
  Settings a moment later (Skip ends it); no later start shows it. Quit from the logo menu: no process is
  left, the note and the RunOnce value are gone, the taskbar and its auto-hide setting are as before, and the
  window has its room back. Start it again and end it with `wowos.exe --quit`: the same.
- `wowos.exe --beside`: the taskbar stays and the dock stands above it. Quit from the logo menu.
- `wowos.exe --safe`: the bar and dock lie over a maximised window. Quit from the logo menu.

### 3. Open at sign-in

Switch it on in Settings: the Run value is `"<folder>\wowos.exe"`. In a virtual machine only, change it to
`"<folder>\wowos.exe" --full` with `reg add`, then sign out and in. WowOS starts in the taskbar's place, as it
would without the option, which is there for the next step: it must outlive an upgrade. Leave it running.

### 4. Upgrade over a copy that has hidden the taskbar

Start WowOS again before each of these.

1. **The same setup file, "Add/Reinstall".** The list of steps says "Asking WowOS to quit..." and the
   taskbar appears. No program of WowOS's is left and the files are replaced. Afterwards the note and
   the RunOnce value are gone, and the Run value is unchanged, including its `--full`.
2. **A setup file with a higher version, "Uninstall before installing".** Raise `version`, build and pack.
   The old uninstaller runs first. The Run value must still have its `--full`, and
   `HKCU\Software\wowos\WowOS` must still exist. The code that keeps them rests on an assumption about
   NSIS that nobody has checked, and this step is the check.
3. **Silent:** `start /wait "" WowOS_<version>_x64-setup.exe /S /R /ARGS "--beside" /NS`, then
   `echo %ERRORLEVEL%`. WowOS comes back beside the taskbar a few seconds later, there is no desktop shortcut,
   and the code is 0.
4. **Passive:** `/P`.

### 5. Uninstall and keep the data

With WowOS running, uninstall from Settings, Apps, and leave the box unticked. The taskbar comes back
during the run, and a message names the two folders that were kept. Afterwards no Run value, RunOnce
value, note or registry entry of WowOS's is left, and no `wowos*` process. Within a minute no
`msedgewebview2.exe` of its own is left either.

### 6. Uninstall and delete the data

Install, start WowOS once, quit it, and uninstall with the box ticked. Both folders and the install folder
are gone. If a message says that some data could not be deleted, note which folders and whether they can
be deleted a minute later. Repeat with `uninstall.exe /S /DELETEAPPDATA`.

Do it in each of these ways, all but the first in a virtual machine only:

- With no design ever chosen: the desktop picture is not touched, and no message is about it.
- After choosing a design on the Wallpaper page: when the uninstaller ends, the picture that was there
  before is back, and `wallpaper.json` and `wallpapers` are gone with the data.
- After choosing a design, and deleting the picture that was on the desktop before from its folder: it
  still comes back, and the message says that it is now in the folder `WowOS` of the Pictures folder, as
  `Wallpaper from before`.
- After choosing a folder of your own pictures with Choose Folder on the Wallpaper page, so that Windows
  shows them as a slideshow: when the uninstaller ends, the slideshow is gone, what was there before is
  back, the pictures in your folder are as they were, and `wallpaper-pictures.json` is gone with the data.
- With "Learn what I open" switched on in Settings, Search, and something opened from Search: `used.json`
  is gone with the data.

### 7. When it has to refuse

In a virtual machine only.

1. **The taskbar cannot be given back.** With WowOS running, hold the note open:
   `$h = [IO.File]::Open("$env:LOCALAPPDATA\WowOS\taskbar-hidden.json", 'Open', 'Read', 'Read')`. Start
   the uninstaller. The taskbar comes back, and after about 40 seconds a Retry or Cancel box names the
   file. Nothing has been removed. Choose Cancel, then `$h.Close()` and uninstall again: it works.
2. **The program is gone.** Quit WowOS. Rename `wowos.exe`, write `{}` to the note, and add a RunOnce value
   named `WowOSRestoreTaskbar` by hand. Uninstall: the message names the note, and the note and the value
   are still there afterwards. Tick the box and repeat: the settings, the log, the web engine data, `used.json`
   and `wallpaper-pictures.json` are deleted, and the note stays; the message says that other files of WowOS's
   may still be there. Clean up by hand.
   If a design was chosen before, the message also says that the desktop picture could not be put back, and
   `wallpaper.json` and `wallpapers` are kept even with the box ticked.
3. **Another copy is running.** While you uninstall, run an `wowos.exe --safe` from a build folder. It must still
   be running afterwards.
4. **Another folder.** Install to `C:\WowOS-A`, start it, then install to `C:\WowOS-B`. The
   taskbar is handed back and A's programs are ended. A's files stay, and the Run value keeps pointing at
   A while A exists.
5. **Installing over a note with no program.** Set up step 2 again and run the setup file without
   uninstalling. Nothing is said, the files are replaced and the note stays. Start WowOS: the taskbar comes
   back.

### 8. "Uninstall WowOS" in the setup file itself

Run the same version again and choose it. The old uninstaller runs, and then the setup goes on to its
folder page to install again; that is how the template works. Cancel there: WowOS is gone. A Run value may
be left behind. It starts nothing, and can be removed in Settings, Apps, Startup.
