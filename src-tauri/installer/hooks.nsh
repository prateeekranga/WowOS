; WowOS's steps in the installer and uninstaller that Tauri's bundler writes (NSIS).
;
; This file is named by `bundle.windows.nsis.installerHooks` in src-tauri/tauri.bundle.conf.json
; and is included at the top of the generated script. That is before the script's own `!define`s
; and `Var`s exist, so everything that needs one of them lives in a hook macro, which is only
; expanded later, inside a section. The functions below use nothing but their own variables
; (and StrLoc, which the template declares before it includes this file).
;
; THIS HAS NEVER BEEN RUN. Nobody has installed or uninstalled with it. Use a virtual machine or a
; spare Windows account, and read "Trying it for the first time" in docs/INSTALLER.md first:
; it lists the steps and what to look at after each.
;
; What it adds to the template, and why:
;
;   Before files are replaced (install, upgrade) and before they are removed (uninstall):
;   1. Ask the copy that runs from the install folder to quit, as Quit in its logo menu does
;      (`wowos.exe --quit`). It gives back what it holds on the desktop: the taskbar, which it hides at a
;      plain start, and the room it keeps at the edges of the screen. What Windows does with
;      that room when a program is ended by force is not documented, so force is only for a copy that
;      does not end when asked. The errand waits up to 20 seconds, starts nothing when no copy runs,
;      and leaves a copy that runs from another folder alone.
;   2. If WowOS's record of a hidden taskbar exists even so (`%LOCALAPPDATA%\WowOS\taskbar-hidden.json`),
;      run `wowos.exe --restore-taskbar` from the installed copy. That asks a running copy to let go
;      of the Windows taskbar and puts back everything WowOS changed. It is the documented way out
;      (README.md, "Getting the taskbar back"). With no record there is nothing to give back, and
;      the errand is not run: without a record it would still reset any bar that looks touched,
;      which can be state set by a taskbar tool that has nothing to do with WowOS.
;      The errand gets 45 seconds. A copy of WowOS that hangs, or an Explorer that does not answer,
;      cannot hold the installer for ever.
;   3. Check that it worked: WowOS deletes the record only once the taskbar is verifiably back. If the
;      record is still there the person is asked to retry or cancel, and nothing is replaced or
;      removed. There is deliberately no "continue anyway": nothing is removed while the taskbar may
;      be hidden. (Cancelling ends the installer with exit code 2, and the template's reinstall
;      page then adds its own "Unable to uninstall!" box. WowOS itself was asked to quit and has to be
;      started again.)
;   4. End the wowos.exe and wowos-guard.exe that still run from the install folder, and only those. A
;      running program holds its file open, and the guard is not known to the template's own "is
;      the app running" check at all. wowos.exe is ended first; the guard is then given up to ten
;      seconds to end by itself (it does, once the shell it watches has gone, after putting back
;      anything that shell had hidden); only what is left is ended by force.
;   5. Look at the record once more. A copy that was started while this was going on may have hidden
;      the taskbar in the meantime, and ending it together with its guard would leave it hidden. If
;      the record is back, the errand runs again, and the same check applies.
;
;   If the record exists and there is no wowos.exe to act on it ("missing"), nothing can be done
;   here. The uninstaller says so and then leaves everything that could still help alone: no
;   program is ended, the RunOnce value stays, and the record is kept even when the person asks
;   for their data to be deleted. It says where the record is.
;
;   A person who deletes the data loses the way back for the desktop picture with it, so that is put back first (`wowos.exe
;   --restore-wallpaper`, only then). It ends with 0 when all is well, and with 2 when it also saved into Pictures\WowOS what was left only
;   with WowOS (a picture whose own file is gone): the uninstaller then says so, and the data goes. Anything else (Explorer did not answer in
;   time, the record is of a later version), or a record and no wowos.exe to act on it, keeps the record and the copies, as the taskbar's note
;   is kept, and the uninstaller says where they are and that they may be deleted by hand. What no way back needs goes even then: the web
;   engine's data, the log, and three files by name (what Search has learned, `used.json`, with the `used.json.tmp` that a write which was cut
;   off leaves, and which folder of pictures was chosen, `wallpaper-pictures.json`).
;
;   After an uninstall: the "start at sign-in" value under Run is removed, and so is the installer's
;   own record of where WowOS was installed; the RunOnce value that a hidden taskbar leaves behind is
;   removed too, but only when the taskbar is back (see above). The person's settings are kept unless
;   they tick the box the template adds to the confirmation page ("Delete the application data"), or
;   pass /DELETEAPPDATA; the uninstaller says where they are. Deleting is tried for about five seconds
;   per folder, because WowOS's web engine may still be closing, and the message says whether it
;   worked.
;
;   After an upgrade that goes through the uninstaller: start at sign-in is put back as it was, and
;   after any install it is pointed at the new copy if the copy it named is gone. Arguments in that
;   command (for example `--full`) are kept.
;
; Command lines (all of these belong to the template; WowOS only documents them). "WowOS_x64-setup.exe"
; stands for the file the build writes, target\release\bundle\nsis\WowOS_<version>_x64-setup.exe:
;
;   WowOS_x64-setup.exe                  the installer with its pages
;   WowOS_x64-setup.exe /P               passive: progress only, no questions
;   WowOS_x64-setup.exe /S               silent
;   ...  /S /R /ARGS "--beside"          silent, then start WowOS as the person, with these arguments.
;                                        Without /R a silent or passive install ends a running WowOS and
;                                        does NOT start it again (the finish page's box does that in the
;                                        pages version, always with no arguments, so a person who runs
;                                        `--beside` returns in the taskbar's place).
;   ...  /S /NS                          silent and no desktop shortcut (silent and passive installs
;                                        make one otherwise, also one the person had deleted)
;   ...  /S /D=C:\Folder                 install folder; must be the last item, no quotes
;   uninstall.exe /S /DELETEAPPDATA      silent, and delete settings, log and web engine data
;   Exit code 2: the run was stopped before anything was changed, for example because the taskbar could
;                                        not be given back. A script that waits for the installer gets it. It does
;                                        not get it from `uninstall.exe`: that copies itself to a temporary folder
;                                        and returns at once, with 0, whatever the copy does afterwards. Only
;                                        `uninstall.exe /S _?=<install folder>` waits, and returns the 2 (it cannot
;                                        delete itself or the folder then; the caller has to).
;
; Known limits (read, not run):
;
;   * Choosing "Uninstall WowOS" on the template's maintenance page (same version) runs the old
;     uninstaller in place (`uninstall.exe _?=<folder>`), and then the template carries on to the
;     folder page and installs again; it has no Quit there. The hook cannot tell that run from an
;     upgrade, so it treats it as one: start at sign-in is kept, and so is the installer's note of
;     the install folder. If the person then cancels, WowOS is gone but a Run value for it remains.
;     That entry starts nothing and shows nothing, and can be removed in Settings, Apps, Startup.
;   * That treatment, and the whole "start at sign-in survives an upgrade" path, rests on one
;     assumption about NSIS: that $EXEDIR equals $INSTDIR when the uninstaller runs in place, and
;     does not when it runs from its temporary copy. Nobody has checked it. If it is wrong, an
;     upgrade through the old uninstaller drops start at sign-in. It needs one manual upgrade with
;     the default choice, then a look at HKCU\Software\Microsoft\Windows\CurrentVersion\Run\WowOS.
;   * An upgrade through the reinstall page runs the OLD uninstaller with the OLD hooks. A mistake
;     in the uninstall half of this file stays in every copy that was installed with it.
;   * Process matching is by the folder of the file a process runs from, as Windows reports it. A
;     different spelling of the same folder (a junction, a subst drive, an 8.3 name) may not match;
;     the template's own "is WowOS running" prompt (Restart Manager) then asks the person to close
;     WowOS, which ends wowos.exe only. A drive root as install folder is never matched.
;   * A silent run that cannot hand the taskbar back stops with exit code 2 and no message (see above
;     for which uninstaller run returns it).
;   * An upgrade through the reinstall page runs the old uninstaller without /UPDATE, and that removes the
;     desktop shortcut along with the Start menu one. The installer makes the Start menu shortcut again
;     by itself and the desktop one only from the finish page's "Create desktop shortcut" box (ticked
;     unless the person unticks it) or in a silent or passive run without /NS.
;   * An install over a folder that has a record of a hidden taskbar but no wowos.exe says nothing and
;     hands nothing back, even after the new files are in place. The new program gives the taskbar back
;     when it starts, and the RunOnce entry does at the next sign-in if it names a program that exists.
;     It is not done at the end of the install because the record can belong to another copy (one built
;     in another folder) that is running and still needs it.
;
; The registry names below are the ones the program uses: crates/wowos-shell/src/autostart.rs and
; crates/wowos-shell/src/taskbar.rs. The record path is `taskbar::marker_path`.

!include "LogicLib.nsh"

!define WOWOS_RUN_KEY "Software\Microsoft\Windows\CurrentVersion\Run"
!define WOWOS_RUN_NAME "WowOS"
!define WOWOS_RUNONCE_KEY "Software\Microsoft\Windows\CurrentVersion\RunOnce"
!define WOWOS_RUNONCE_NAME "WowOSRestoreTaskbar"
!define WOWOS_RECORD "$LOCALAPPDATA\WowOS\taskbar-hidden.json"
; What was on the desktop before WowOS's own picture, with the copies of it that lie beside (wallpapers\before, and "before (kept)" and so on
; for copies that no record speaks of any more).
!define WOWOS_WALLPAPER_RECORD "$LOCALAPPDATA\WowOS\wallpaper.json"
!define WOWOS_WALLPAPER_FOLDER "$LOCALAPPDATA\WowOS\wallpapers"
!define WOWOS_WALLPAPER_COPIES "${WOWOS_WALLPAPER_FOLDER}\before"

; How long the errand may take, in milliseconds. It waits at most about 31 seconds for Explorer
; itself (a second and a half, then up to 30 tries a second apart).
!define WOWOS_ERRAND_LIMIT 45000
; How long asking a running copy to quit may take. The errand itself waits 20 seconds for that copy.
!define WOWOS_QUIT_LIMIT 30000

; Ends the programs that run from the folder in the environment variable WOWOS_INSTALL_DIR, and
; only those: a program is ours when the FOLDER of the file it runs from is that folder (not any
; deeper one, and not a longer name that merely starts the same), so a copy built or installed
; anywhere else is left alone. wowos.exe first, then the guard once it has had ten seconds to end
; by itself. Exit code 3 when the folder is a drive root (nothing is ended), 1 on any other error
; (the first error stops the script before anything further is ended).
; Written for Windows PowerShell 5.1, which is part of Windows 11. `$$` is NSIS for `$`. It must not
; contain a double quote: it is passed inside "..." on the command line.
!define WOWOS_STOP_COMMAND `$$ErrorActionPreference='Stop'; $$f=[IO.Path]::GetFullPath($$env:WOWOS_INSTALL_DIR); if($$f -eq [IO.Path]::GetPathRoot($$f)){exit 3}; $$d=$$f.TrimEnd('\'); function Mine($$n){Get-Process -Name $$n -ErrorAction SilentlyContinue|Where-Object{$$_.Path -and [IO.Path]::GetDirectoryName($$_.Path) -ieq $$d}}; Mine wowos|Stop-Process -Force -ErrorAction SilentlyContinue; for($$i=0;$$i -lt 20 -and (Mine wowos-guard);$$i++){Start-Sleep -Milliseconds 500}; Mine wowos-guard|Stop-Process -Force -ErrorAction SilentlyContinue`

; The folder to work on, and how it went: "ok", "stuck" (the taskbar record is still there) or
; "missing" (there is a record but no wowos.exe to act on it).
Var WowOSDir
Var WowOSResult
Var WowOSTries
Var WowOSExit
Var WowOSTool
Var WowOSPrevious
; The "start at sign-in" command that was registered, split into the program's path and the rest,
; and whether this uninstall is one half of an upgrade.
Var WowOSAutostart
Var WowOSPath
Var WowOSTail
Var WowOSPos
Var WowOSFirst
Var WowOSUpgrading
; 1 when the Run value cannot be understood well enough to rewrite it (see WowOSSplitCommand).
Var WowOSKeepValue
; Uninstall: how the hand-back went (kept from PREUNINSTALL for POSTUNINSTALL), whether the record
; and the entry that gives the taskbar back must stay, and the data folders that could not be deleted.
Var WowOSOutcome
Var WowOSKeep
; 1 when the desktop picture that was there before WowOS's own could not be put back, so that its record and its copies must stay; 2 when a
; picture that was left only with WowOS has been saved into Pictures.
Var WowOSWallKeep
Var WowOSFolder
Var WowOSFailed
Var WowOSHandle
Var WowOSEntry
Var WowOSOnly

; Asks the copy that runs from $WowOSDir to quit, and waits for it. How that went is only written to
; the list of steps: what follows looks for itself.
!macro WowOSQuitFunction un
  Function ${un}WowOSQuit
    DetailPrint "Asking WowOS to quit..."
    nsExec::Exec /TIMEOUT=${WOWOS_QUIT_LIMIT} `"$WowOSDir\wowos.exe" --quit`
    Pop $WowOSExit
    ${If} $WowOSExit != "0"
      DetailPrint "WowOS did not quit when asked ($WowOSExit)."
    ${EndIf}
  FunctionEnd
!macroend
!insertmacro WowOSQuitFunction ""
!insertmacro WowOSQuitFunction "un."

; Runs the errand and waits for the record to go. Sets $WowOSResult to "ok" or "stuck".
!macro WowOSHandBackFunction un
  Function ${un}WowOSHandBack
    StrCpy $WowOSResult "ok"
    DetailPrint "Giving the Windows taskbar back..."
    ; Asks a running copy to let go first, then puts the taskbar back. The errand prints nothing, so
    ; the limit is the whole time it may take. When it is up, nsExec ends the errand (tried with a
    ; stand-in program) and answers "timeout".
    nsExec::Exec /TIMEOUT=${WOWOS_ERRAND_LIMIT} `"$WowOSDir\wowos.exe" --restore-taskbar`
    Pop $WowOSExit

    ; The guard may be finishing the same job at this moment, so give it a few seconds. After a
    ; time-out the errand is not trusted to finish: the record is looked at once and, if it is
    ; still there, that is "stuck".
    StrCpy $WowOSTries 0
    ${If} $WowOSExit == "timeout"
      DetailPrint "The taskbar errand did not finish in time."
      StrCpy $WowOSTries 8
    ${EndIf}
    ${While} ${FileExists} "${WOWOS_RECORD}"
      ${If} $WowOSTries >= 8
        StrCpy $WowOSResult "stuck"
        ${Break}
      ${EndIf}
      IntOp $WowOSTries $WowOSTries + 1
      Sleep 1000
    ${EndWhile}
  FunctionEnd
!macroend
!insertmacro WowOSHandBackFunction ""
!insertmacro WowOSHandBackFunction "un."

; Puts the picture back that was on the desktop before WowOS's own picture came, from WowOS's record of it, which lies in the data that an
; uninstall with "delete the application data" is about to delete. The errand has no window and prints nothing, and it ends with 0 when nothing
; was owed or it was put back, and with 2 when it also saved into Pictures what was left only with WowOS. If it cannot be done, or there is a
; record (or copies that were kept) and nothing to act on it, $WowOSWallKeep is 1 and the record and the copies are not deleted with the rest:
; the person asked for the data to go, not for the old picture of the desktop, whose original may be gone. The picture that WowOS drew stays
; on the desktop meanwhile. The wallpaper is not touched when the data stays.
!macro WowOSWallpaperBackFunction un
  Function ${un}WowOSWallpaperBack
    StrCpy $WowOSWallKeep 0
    ${If} ${FileExists} "$WowOSDir\wowos.exe"
      DetailPrint "Giving the desktop picture back..."
      nsExec::Exec /TIMEOUT=${WOWOS_ERRAND_LIMIT} `"$WowOSDir\wowos.exe" --restore-wallpaper`
      Pop $WowOSExit
      ${If} $WowOSExit == "2"
        StrCpy $WowOSWallKeep 2
      ${ElseIf} $WowOSExit != "0"
        DetailPrint "The picture that was on the desktop before WowOS's own could not be put back ($WowOSExit)."
        StrCpy $WowOSWallKeep 1
      ${EndIf}
    ${ElseIf} ${FileExists} "${WOWOS_WALLPAPER_RECORD}"
    ${OrIf} ${FileExists} "${WOWOS_WALLPAPER_COPIES}*"
      DetailPrint "There is a record of the desktop picture but no wowos.exe to put it back."
      StrCpy $WowOSWallKeep 1
    ${EndIf}
  FunctionEnd
!macroend
!insertmacro WowOSWallpaperBackFunction "un."

; Ends the WowOS programs that run from $WowOSDir (see WOWOS_STOP_COMMAND).
!macro WowOSStopFunction un
  Function ${un}WowOSStop
    ; Nothing can be running from a folder that holds neither program.
    ${IfNot} ${FileExists} "$WowOSDir\wowos.exe"
    ${AndIfNot} ${FileExists} "$WowOSDir\wowos-guard.exe"
      Return
    ${EndIf}

    DetailPrint "Making sure no WowOS program from $WowOSDir is still running..."
    System::Call 'Kernel32::SetEnvironmentVariable(t "WOWOS_INSTALL_DIR", t "$WowOSDir")i'
    ; This installer is a 32-bit program. Windows PowerShell must be the 64-bit one, or it cannot
    ; read the path of a 64-bit process.
    StrCpy $WowOSTool "$SYSDIR\WindowsPowerShell\v1.0\powershell.exe"
    ${If} ${FileExists} "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
      StrCpy $WowOSTool "$WINDIR\Sysnative\WindowsPowerShell\v1.0\powershell.exe"
    ${EndIf}
    ; The script itself needs about ten seconds at most; the limit is for a PowerShell that hangs.
    nsExec::Exec /TIMEOUT=45000 `"$WowOSTool" -NoProfile -NonInteractive -Command "${WOWOS_STOP_COMMAND}"`
    Pop $WowOSExit
    ${If} $WowOSExit == "3"
      DetailPrint "$WowOSDir is a drive root, so no program was ended automatically."
    ${ElseIf} $WowOSExit != "0"
      DetailPrint "Could not end WowOS's programs automatically ($WowOSExit). If one is still running you will be asked to close it."
    ${EndIf}
    ; Let Windows release the files.
    Sleep 700
  FunctionEnd
!macroend
!insertmacro WowOSStopFunction ""
!insertmacro WowOSStopFunction "un."

; The whole job for $WowOSDir. Leaves "ok", "stuck" or "missing" in $WowOSResult.
!macro WowOSLetGoFunction un
  Function ${un}WowOSLetGo
    StrCpy $WowOSResult "ok"

    ${If} ${FileExists} "$WowOSDir\wowos.exe"
      ; In either mode this gives everything back, so what follows is for a copy that did not quit, and
      ; for a record that an earlier one left behind.
      Call ${un}WowOSQuit
      ; Only when there is something to give back. A copy that has hidden the taskbar always has a
      ; record (it writes one before it hides anything and writes it again if it goes missing).
      ${If} ${FileExists} "${WOWOS_RECORD}"
        Call ${un}WowOSHandBack
      ${EndIf}
    ${ElseIf} ${FileExists} "${WOWOS_RECORD}"
      StrCpy $WowOSResult "missing"
    ${EndIf}

    ; Never go on to end the programs while the taskbar may still be hidden: the guard is what
    ; would put it back. And never when there is a record and nothing to act on it: whatever still
    ; runs may be the only thing that can.
    ${If} $WowOSResult == "ok"
      Call ${un}WowOSStop

      ; The check above is a few seconds old. A copy started in the meantime may have hidden the
      ; taskbar, and ending it together with its guard leaves the taskbar hidden. The programs are
      ; gone now, so this is a plain restore.
      ${If} ${FileExists} "${WOWOS_RECORD}"
        ${If} ${FileExists} "$WowOSDir\wowos.exe"
          DetailPrint "A new record of a hidden taskbar appeared; giving the taskbar back again."
          Call ${un}WowOSHandBack
        ${Else}
          StrCpy $WowOSResult "missing"
        ${EndIf}
      ${EndIf}
    ${EndIf}
  FunctionEnd
!macroend
!insertmacro WowOSLetGoFunction ""
!insertmacro WowOSLetGoFunction "un."

; Whether the only thing left in $WowOSFolder is the file `uninstall.exe`: sets $WowOSOnly to 1 or 0.
; Uninstaller only.
Function un.WowOSOnlyUninstallerLeft
  StrCpy $WowOSOnly 1
  FindFirst $WowOSHandle $WowOSEntry "$WowOSFolder\*.*"
  ${While} $WowOSEntry != ""
    ${If} $WowOSEntry != "."
    ${AndIf} $WowOSEntry != ".."
    ${AndIf} $WowOSEntry != "uninstall.exe"
      StrCpy $WowOSOnly 0
      ${Break}
    ${EndIf}
    FindNext $WowOSHandle $WowOSEntry
  ${EndWhile}
  FindClose $WowOSHandle
FunctionEnd

; Deletes the folder in $WowOSFolder with everything in it, trying again for about five seconds
; because the web engine's processes may still be closing. Adds the folder to $WowOSFailed
; (one per line) when it is still there afterwards. Uninstaller only.
Function un.WowOSRemoveFolder
  ${If} $WowOSFolder == ""
    Return
  ${EndIf}
  StrCpy $WowOSTries 0
  ${Do}
    RmDir /r "$WowOSFolder"
    ${IfNot} ${FileExists} "$WowOSFolder"
      ${Break}
    ${EndIf}
    ; An uninstaller that runs in place (`_?=`, which is how an upgrade runs the old one) is a file of the
    ; folder it is asked to delete, and Windows does not delete a program that is running. The installer
    ; that started it removes the file and the folder afterwards, so that is not a failure.
    ${If} $WowOSFolder == $EXEDIR
      Call un.WowOSOnlyUninstallerLeft
      ${If} $WowOSOnly = 1
        ${Break}
      ${EndIf}
    ${EndIf}
    ${If} $WowOSTries >= 10
      ${If} $WowOSFailed == ""
        StrCpy $WowOSFailed "$WowOSFolder"
      ${Else}
        StrCpy $WowOSFailed "$WowOSFailed$\n$WowOSFolder"
      ${EndIf}
      ${Break}
    ${EndIf}
    IntOp $WowOSTries $WowOSTries + 1
    Sleep 500
  ${Loop}
FunctionEnd

; Splits the "start at sign-in" command in $WowOSAutostart into the program's path ($WowOSPath) and
; whatever follows it ($WowOSTail, as it was, with the space in front). The program writes only
; "path", but the value can have been edited (`"path" --full`), and a person may have left the quotes out.
; Sets $WowOSKeepValue to 1 when the value cannot be taken apart (no quotes, no file of that name, and no
; ".exe" to say where the path ends): the caller then leaves it as it is.
Function WowOSSplitCommand
  StrCpy $WowOSPath $WowOSAutostart
  StrCpy $WowOSTail ""
  StrCpy $WowOSKeepValue 0
  StrCpy $WowOSFirst $WowOSAutostart 1
  ${If} $WowOSFirst == "$\""
    ; The path is what stands between the quotes. Without a closing quote it is all the rest.
    StrCpy $WowOSPath $WowOSAutostart "" 1
    ${StrLoc} $WowOSPos $WowOSPath "$\"" ">"
    ${If} $WowOSPos != ""
      StrCpy $WowOSTail $WowOSPath "" $WowOSPos
      StrCpy $WowOSTail $WowOSTail "" 1 ; without the closing quote
      ${If} $WowOSPos = 0
        StrCpy $WowOSPath ""
      ${Else}
        StrCpy $WowOSPath $WowOSPath $WowOSPos
      ${EndIf}
    ${EndIf}
  ${ElseIfNot} ${FileExists} "$WowOSAutostart"
    ; No quotes, and the whole value is no file. A space does not say where the path ends (a folder
    ; name can have one), but the name of a program ends with ".exe" (capitals do not matter): the path
    ; ends after the first one, and what follows is the arguments.
    ${StrLoc} $WowOSPos $WowOSAutostart ".exe" ">"
    ${If} $WowOSPos == ""
      StrCpy $WowOSKeepValue 1
    ${Else}
      IntOp $WowOSPos $WowOSPos + 4
      StrCpy $WowOSPath $WowOSAutostart $WowOSPos
      StrCpy $WowOSTail $WowOSAutostart "" $WowOSPos
    ${EndIf}
  ${EndIf}
FunctionEnd

; Runs the function above for `dir` until it is "ok" or the person gives up. Gives up by aborting
; the whole install or uninstall before anything has been changed. When the program that could act
; on a leftover record is gone, an uninstall says so (`warn` is 1); an install does not, because the
; program it is about to put there gives the taskbar back the first time it starts.
!macro WowOSMakeSure un id dir warn
  StrCpy $WowOSDir "${dir}"
  wowos_${id}_try:
    Call ${un}WowOSLetGo
    ${If} $WowOSResult == "stuck"
      MessageBox MB_RETRYCANCEL|MB_ICONEXCLAMATION "WowOS could not give the Windows taskbar back, so nothing has been replaced or removed yet.$\n$\nWhile the taskbar is hidden WowOS keeps a note in this file, and it is still there:$\n${WOWOS_RECORD}$\n$\nWowOS was asked to quit; start it again when this is done. Windows Explorer may be restarting, or something may be holding that file.$\n$\nChoose Retry to try again, or Cancel to stop." /SD IDCANCEL IDRETRY wowos_${id}_try
      Abort "Stopped: WowOS could not give the Windows taskbar back, so nothing was changed."
    ${EndIf}
    !if "${warn}" == "1"
    ${If} $WowOSResult == "missing"
      MessageBox MB_OK|MB_ICONEXCLAMATION "WowOS left a note that the Windows taskbar is hidden:$\n${WOWOS_RECORD}$\n$\nbut its program file is no longer in $WowOSDir, so nothing can give the taskbar back.$\n$\nThe note, and the entry that gives the taskbar back at the next sign-in, are being kept. To put things right, install WowOS again and run  wowos.exe --restore-taskbar  from its folder, or turn off $\"Automatically hide the taskbar$\" in Settings, Personalization, Taskbar, Taskbar behaviors.$\n$\nSigning out or restarting Windows Explorer shows the taskbar again but does not undo that setting." /SD IDOK
    ${EndIf}
    !endif
!macroend

; ---- Install and upgrade ----------------------------------------------------------------------

!macro NSIS_HOOK_PREINSTALL
  ; Runs before any file is copied. If WowOS is already installed (an upgrade, a repair, or a
  ; reinstall over a running copy), the old program lets go of the taskbar and is stopped first.
  !insertmacro WowOSMakeSure "" install "$INSTDIR" 0

  ; The previous copy may be in another folder than the one chosen now.
  ReadRegStr $WowOSPrevious SHCTX "${MANUPRODUCTKEY}" ""
  ${If} $WowOSPrevious != ""
  ${AndIf} $WowOSPrevious != $INSTDIR
    !insertmacro WowOSMakeSure "" previous "$WowOSPrevious" 0
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTINSTALL
  ; If the person had "start at sign-in" on and the copy it points at is gone (WowOS was installed
  ; to another folder this time), point it at this copy and keep whatever arguments followed the
  ; path. Left alone in every other case.
  ReadRegStr $WowOSAutostart HKCU "${WOWOS_RUN_KEY}" "${WOWOS_RUN_NAME}"
  ${If} $WowOSAutostart != ""
    Call WowOSSplitCommand
    ${If} $WowOSKeepValue <> 1
    ${AndIfNot} ${FileExists} "$WowOSPath"
      WriteRegStr HKCU "${WOWOS_RUN_KEY}" "${WOWOS_RUN_NAME}" "$\"$INSTDIR\${MAINBINARYNAME}.exe$\"$WowOSTail"
    ${EndIf}
  ${EndIf}
!macroend

; ---- Uninstall --------------------------------------------------------------------------------

!macro NSIS_HOOK_PREUNINSTALL
  ; Windows does not delete a folder that is some program's current folder, and NSIS's RMDir does not
  ; try. The uninstaller may be standing in the install folder (which by default is the data folder as
  ; well), so move out of it before anything is deleted, the template's own RMDir "$INSTDIR" included.
  SetOutPath $TEMP

  ; When the installer upgrades by running this uninstaller, it runs it in place, from the install
  ; folder itself (`_?=`). From the Start menu or Settings the uninstaller first copies itself to a
  ; temporary folder, so there it is somewhere else. The updater says so with /UPDATE. (An
  ; assumption, not tested: see "Known limits" at the top.)
  StrCpy $WowOSUpgrading 0
  ${If} $UpdateMode = 1
  ${OrIf} $EXEDIR == $INSTDIR
    StrCpy $WowOSUpgrading 1
  ${EndIf}

  ; The template deletes this value on every uninstall that is not /UPDATE. Remember it, so an
  ; upgrade can put it back.
  ReadRegStr $WowOSAutostart HKCU "${WOWOS_RUN_KEY}" "${WOWOS_RUN_NAME}"

  !insertmacro WowOSMakeSure "un." uninstall "$INSTDIR" 1
  ; Kept for POSTUNINSTALL: "ok" or "missing" (a "stuck" run has ended the uninstall above).
  StrCpy $WowOSOutcome $WowOSResult

  ; The desktop picture is the person's, and what was on it before WowOS's own picture is in the data that is about to go, with the way back.
  ; So it is put back now, while the program that can do that is still here, whenever the data is about to go, also when the box was ticked on
  ; the way to another version. An upgrade that keeps the data, and an uninstall that keeps it, keep the way back.
  StrCpy $WowOSWallKeep 0
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    Call un.WowOSWallpaperBack
  ${EndIf}
!macroend

!macro NSIS_HOOK_POSTUNINSTALL
  ; The entry that would give the taskbar back at the next sign-in, and the record it works from,
  ; are the last way back. They stay unless the taskbar is known to be back: the hand-back worked
  ; (not "missing") and no new record has appeared since.
  StrCpy $WowOSKeep 0
  ${If} $WowOSOutcome != "ok"
  ${OrIf} ${FileExists} "${WOWOS_RECORD}"
    StrCpy $WowOSKeep 1
  ${EndIf}
  ${If} $WowOSKeep = 0
    DeleteRegValue HKCU "${WOWOS_RUNONCE_KEY}" "${WOWOS_RUNONCE_NAME}"
  ${EndIf}

  ${If} $WowOSUpgrading = 1
    ; Being replaced, not removed: start at sign-in stays as the person had it.
    ${If} $WowOSAutostart != ""
      WriteRegStr HKCU "${WOWOS_RUN_KEY}" "${WOWOS_RUN_NAME}" "$WowOSAutostart"
    ${EndIf}
  ${Else}
    DeleteRegValue HKCU "${WOWOS_RUN_KEY}" "${WOWOS_RUN_NAME}"
    ; The installer's own note of where WowOS was installed.
    DeleteRegKey SHCTX "${MANUPRODUCTKEY}"
    DeleteRegKey /ifempty SHCTX "${MANUKEY}"
  ${EndIf}

  ; Settings are the person's. They stay unless the person ticked the box on the confirmation page
  ; or passed /DELETEAPPDATA. (The template's own deletion looks in folders named after the app's
  ; identifier, which WowOS does not use, so the real folders are removed here.) The condition is
  ; the one under which NSIS_HOOK_PREUNINSTALL has put the desktop picture back: keep the two alike.
  SetShellVarContext current
  ${If} $DeleteAppDataCheckboxState = 1
  ${AndIf} $UpdateMode <> 1
    StrCpy $WowOSFailed ""
    StrCpy $WowOSFolder "$APPDATA\WowOS"
    Call un.WowOSRemoveFolder
    ${If} $WowOSKeep = 1
    ${OrIf} $WowOSWallKeep = 1
      ; The web engine's data and the log go, and by name the files that no way back needs: what Search has learned (and what a write of it that
      ; was cut off leaves beside it) and which folder of pictures was chosen. The rest of the folder stays, for the records in it. Without the
      ; taskbar's nothing could undo its auto-hide setting, and without the desktop's the picture that was there before WowOS's own would have no
      ; way back and perhaps no other copy.
      StrCpy $WowOSFolder "$LOCALAPPDATA\WowOS\webview"
      Call un.WowOSRemoveFolder
      StrCpy $WowOSFolder "$LOCALAPPDATA\WowOS\logs"
      Call un.WowOSRemoveFolder
      Delete "$LOCALAPPDATA\WowOS\used.json"
      Delete "$LOCALAPPDATA\WowOS\used.json.tmp"
      Delete "$LOCALAPPDATA\WowOS\wallpaper-pictures.json"
    ${Else}
      StrCpy $WowOSFolder "$LOCALAPPDATA\WowOS"
      Call un.WowOSRemoveFolder
    ${EndIf}

    ${If} $WowOSFailed == ""
      ${If} $WowOSKeep = 1
        DetailPrint "Deleted WowOS's settings, log and web engine data. Kept ${WOWOS_RECORD}, the record of a hidden taskbar, and what else is in its folder."
        ${If} $PassiveMode <> 1
          MessageBox MB_OK|MB_ICONINFORMATION "WowOS has been removed, and its settings, log and web engine data deleted.$\n$\nWowOS's note that your taskbar is hidden was kept on purpose:$\n${WOWOS_RECORD}$\nIt is what undoes the taskbar's auto-hide setting. Install WowOS again and run  wowos.exe --restore-taskbar  to use it.$\n$\nOther files of WowOS's in the same folder may still be there as well." /SD IDOK
        ${EndIf}
      ${Else}
        DetailPrint "Deleted WowOS's settings and log."
      ${EndIf}
      ${If} $WowOSWallKeep = 1
        DetailPrint "Kept ${WOWOS_WALLPAPER_RECORD} and ${WOWOS_WALLPAPER_FOLDER}, the way back for the desktop picture."
        ${If} $PassiveMode <> 1
          MessageBox MB_OK|MB_ICONINFORMATION "WowOS could not put back the desktop picture that you had before.$\n$\nIts copy was kept in the folders whose names begin with $\"before$\", in:$\n${WOWOS_WALLPAPER_FOLDER}$\n$\nYou can choose it in Windows Settings, Personalization, Background, and delete the folder when you do not need it any more." /SD IDOK
        ${EndIf}
      ${ElseIf} $WowOSWallKeep = 2
        DetailPrint "Saved the desktop picture from before into the WowOS folder of the Pictures folder."
        ${If} $PassiveMode <> 1
          MessageBox MB_OK|MB_ICONINFORMATION "A desktop picture that you had before WowOS's was left only with WowOS. It is now in the folder $\"WowOS$\" of your Pictures folder, as $\"Wallpaper from before$\"." /SD IDOK
        ${EndIf}
      ${EndIf}
    ${Else}
      DetailPrint "Could not delete everything. Still there: $WowOSFailed"
      ${If} $PassiveMode <> 1
        MessageBox MB_OK|MB_ICONEXCLAMATION "WowOS has been removed, but some of its data could not be deleted, because something still has files in it open:$\n$WowOSFailed$\n$\nWowOS's web engine may still be closing. Delete the folder by hand in a minute, or after restarting Windows." /SD IDOK
      ${EndIf}
    ${EndIf}
  ${ElseIf} $WowOSUpgrading <> 1
    DetailPrint "Kept WowOS's settings and log in $APPDATA\WowOS and $LOCALAPPDATA\WowOS."
    ${If} $PassiveMode <> 1
      ${If} $WowOSKeep = 1
        MessageBox MB_OK|MB_ICONINFORMATION "WowOS has been removed.$\n$\nYour settings and log were kept, in:$\n$APPDATA\WowOS$\n$LOCALAPPDATA\WowOS$\n$\nSo was the note that your taskbar is hidden, and the entry that gives the taskbar back at the next sign-in. The note is:$\n${WOWOS_RECORD}$\nInstall WowOS again and run  wowos.exe --restore-taskbar  to use it." /SD IDOK
      ${Else}
        MessageBox MB_OK|MB_ICONINFORMATION "WowOS has been removed.$\n$\nYour settings and log were kept, in:$\n$APPDATA\WowOS$\n$LOCALAPPDATA\WowOS$\n$\nDelete those folders if you want them gone, or tick $\"$(deleteAppData)$\" the next time you uninstall." /SD IDOK
      ${EndIf}
    ${EndIf}
  ${EndIf}
!macroend
