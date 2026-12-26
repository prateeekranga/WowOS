//! Things the shell does to the whole session: lock, sleep, restart, sign out, and a few shortcuts
//! into Windows' own tools.

use std::mem::size_of;

use windows::Win32::Foundation::{CloseHandle, HANDLE, HWND, LPARAM, LUID, WPARAM};
use windows::Win32::Security::{
    AdjustTokenPrivileges, LUID_AND_ATTRIBUTES, LookupPrivilegeValueW, SE_PRIVILEGE_ENABLED, SE_SHUTDOWN_NAME,
    TOKEN_ADJUST_PRIVILEGES, TOKEN_PRIVILEGES, TOKEN_QUERY,
};
use windows::Win32::System::Power::SetSuspendState;
use windows::Win32::System::Shutdown::{
    EWX_HYBRID_SHUTDOWN, EWX_LOGOFF, EWX_REBOOT, EWX_SHUTDOWN, EXIT_WINDOWS_FLAGS, ExitWindowsEx, LockWorkStation,
    SHTDN_REASON_FLAG_PLANNED, SHTDN_REASON_MAJOR_OTHER,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::{
    FOLDERID_System, KF_FLAG_DEFAULT, SHEmptyRecycleBinW, SHGetKnownFolderPath, SHQUERYRBINFO, SHQueryRecycleBinW,
};
use windows::Win32::UI::WindowsAndMessaging::{GetShellWindow, PostMessageW, SC_MONITORPOWER, WM_SYSCOMMAND};
use windows::core::PCWSTR;

use crate::control;
use crate::util::take_pwstr;

/// Restarting and shutting down need a right that every user has but that is switched off by default.
fn allow_shutdown() -> bool {
    // SAFETY: the token handle is checked and closed; the structures are valid for the calls.
    unsafe {
        let mut token = HANDLE::default();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY, &mut token).is_err() {
            return false;
        }
        let mut luid = LUID::default();
        let found = LookupPrivilegeValueW(PCWSTR::null(), SE_SHUTDOWN_NAME, &mut luid).is_ok();
        let granted = found && {
            let wanted = TOKEN_PRIVILEGES {
                PrivilegeCount: 1,
                Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
            };
            AdjustTokenPrivileges(token, false, Some(&wanted), size_of::<TOKEN_PRIVILEGES>() as u32, None, None).is_ok()
        };
        let _ = CloseHandle(token);
        granted
    }
}

fn exit_windows(flags: EXIT_WINDOWS_FLAGS) -> bool {
    // SAFETY: plain call. Apps get the usual chance to ask about unsaved work.
    unsafe { ExitWindowsEx(flags, SHTDN_REASON_MAJOR_OTHER | SHTDN_REASON_FLAG_PLANNED) }.is_ok()
}

pub fn lock() -> bool {
    // SAFETY: plain call.
    unsafe { LockWorkStation() }.is_ok()
}

/// Puts the computer to sleep. Returns when it wakes, so call it from a thread that can wait.
pub fn sleep() -> bool {
    // SAFETY: plain calls.
    unsafe {
        if SetSuspendState(false, false, false) {
            return true;
        }
        // Some computers have no sleep state to enter; turning the display off sends those into
        // their low-power idle instead.
        let shell = GetShellWindow();
        !shell.is_invalid() && PostMessageW(Some(shell), WM_SYSCOMMAND, WPARAM(SC_MONITORPOWER as usize), LPARAM(2)).is_ok()
    }
}

pub fn restart() -> bool {
    allow_shutdown() && exit_windows(EWX_REBOOT)
}

pub fn shut_down() -> bool {
    allow_shutdown() && exit_windows(EWX_SHUTDOWN | EWX_HYBRID_SHUTDOWN)
}

pub fn sign_out() -> bool {
    exit_windows(EWX_LOGOFF)
}

/// The address of a page of Windows' Settings (`""` is its first page).
pub fn settings_address(page: &str) -> String {
    format!("ms-settings:{page}")
}

/// What is handed to Windows to open the Task Manager.
pub const TASK_MANAGER: &str = "taskmgr.exe";

/// Tools of Windows that are in no list of apps: the word of the action that opens one, and its file in Windows' system folder.
const TOOLS: [(&str, &str); 3] = [
    ("device-manager", "devmgmt.msc"),
    ("disk-management", "diskmgmt.msc"),
    ("system-properties", "SystemPropertiesAdvanced.exe"),
];

/// The tool that the action `id` opens: its word, and the whole path of its file, so that Windows looks for it nowhere else.
pub fn tool(id: &str) -> Option<(&'static str, String)> {
    let (word, file) = *TOOLS.iter().find(|(word, _)| *word == id)?;
    // SAFETY: a plain call; the string it gives is Windows' and is freed by `take_pwstr`.
    let folder = unsafe { take_pwstr(SHGetKnownFolderPath(&FOLDERID_System, KF_FLAG_DEFAULT, None).ok()?) };
    Some((word, format!(r"{folder}\{file}")))
}

pub fn windows_settings(page: &str) -> bool {
    control::open(&settings_address(page))
}

pub fn task_manager() -> bool {
    control::open(TASK_MANAGER)
}

/// Whether the recycle bin holds anything.
pub fn bin_is_full() -> bool {
    let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    // SAFETY: `info` is valid and its size field is set. A null path means every drive.
    unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.is_ok() && info.i64NumItems > 0
}

/// Empties the recycle bin. Windows asks the person to confirm first.
pub fn empty_bin(owner: Option<HWND>) -> bool {
    // SAFETY: plain call; no flags, so the confirmation, progress and sound are all as usual.
    unsafe { SHEmptyRecycleBinW(owner, PCWSTR::null(), 0) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_page_of_windows_settings_has_an_address_of_that_form() {
        assert_eq!(settings_address(""), "ms-settings:");
        assert_eq!(settings_address("network"), "ms-settings:network");
        assert_eq!(settings_address("powersleep"), "ms-settings:powersleep");
        assert_eq!(TASK_MANAGER, "taskmgr.exe");
    }

    #[test]
    fn each_tool_of_windows_is_a_file_that_windows_has_and_nothing_else_is_one() {
        for (word, file) in TOOLS {
            let (told, path) = tool(word).unwrap();
            assert_eq!(told, word);
            assert!(std::path::Path::new(&path).is_absolute() && path.ends_with(file), "{word}");
            assert!(std::path::Path::new(&path).is_file(), "{word}: this Windows has no {file}");
        }
        for other in ["", "device", "devmgmt.msc", "DEVICE-MANAGER", "cmd"] {
            assert_eq!(tool(other), None, "{other}");
        }
    }
}
