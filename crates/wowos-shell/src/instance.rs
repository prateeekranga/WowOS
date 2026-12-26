//! Making sure only one copy of the shell runs in a session, and finding out about the one that does.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicIsize, Ordering};
use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ALREADY_EXISTS, ERROR_FILE_NOT_FOUND, GetLastError, HANDLE, HWND, WAIT_OBJECT_0,
};
use windows::Win32::System::Threading::{
    CreateMutexW, OpenMutexW, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE,
    SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject,
};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::core::{PCWSTR, w};

use crate::apps;

/// The name of the claim. It is the one from when the program was called Oriel, and stays so on purpose: a copy from
/// that time and a copy of today then never run at once, which would be two bars, two docks and two programs that
/// each think the taskbar is theirs to hide and to give back. Change it only together with `desk.rs`'s window class,
/// and only when no copy older than 0.4.0 is in use anywhere.
const NAME: PCWSTR = w!("Local\\Oriel.Shell.Instance");

/// Held for as long as this copy runs.
pub struct Instance(HANDLE);

// The handle is only ever closed by the system when the process ends, or by `release`.
unsafe impl Send for Instance {}
unsafe impl Sync for Instance {}

/// The claim of this process on the session, for `release`. 0 when it has none.
static CLAIMED: AtomicIsize = AtomicIsize::new(0);

/// Claims the session. Returns `None` if another copy already has it.
pub fn claim() -> Option<Instance> {
    let instance = claim_name(NAME)?;
    CLAIMED.store(instance.0.0 as isize, Ordering::SeqCst);
    Some(instance)
}

/// Lets go of the claim while the process still runs: for a copy that has given everything back and only stays to finish
/// something. Another copy can start from then on.
pub fn release() {
    release_claim(&CLAIMED);
}

fn release_claim(claimed: &AtomicIsize) {
    let handle = claimed.swap(0, Ordering::SeqCst);
    if handle != 0 {
        // SAFETY: the handle of this process's own claim. It is taken out first, so it is closed once.
        let _ = unsafe { CloseHandle(HANDLE(handle as *mut _)) };
    }
}

/// Whether a copy runs in this session at this moment.
pub fn is_claimed() -> bool {
    is_taken(NAME)
}

fn claim_name(name: PCWSTR) -> Option<Instance> {
    // SAFETY: the name is null-terminated. The handle of a claim is deliberately kept until the process
    // ends. One to somebody else's claim is closed at once: any open handle keeps the name taken, also
    // after the copy that claimed it has gone.
    unsafe {
        let handle = CreateMutexW(None, false, name).ok()?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            let _ = CloseHandle(handle);
            return None;
        }
        Some(Instance(handle))
    }
}

fn is_taken(name: PCWSTR) -> bool {
    // SAFETY: the name is null-terminated; the handle is closed at once, for the reason above.
    unsafe {
        match OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, false, name) {
            Ok(handle) => {
                let _ = CloseHandle(handle);
                true
            }
            // Anything else than "no such name", for example a copy that runs as administrator and does
            // not let us open its claim, means that there is one.
            Err(error) => error.code() != ERROR_FILE_NOT_FOUND.to_hresult(),
        }
    }
}

/// A process held open, to learn which file it runs from and when it ends.
pub struct Process(HANDLE);

impl Process {
    /// The process a window belongs to. `None` if it has gone, or if Windows does not let us look.
    pub fn of_window(window: HWND) -> Option<Process> {
        let mut pid = 0;
        // SAFETY: a query with a valid out pointer; a window that has gone is answered with 0.
        let thread = unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
        if thread == 0 { None } else { Process::open(pid) }
    }

    pub fn open(pid: u32) -> Option<Process> {
        // SAFETY: the handle is closed when the value is dropped.
        unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid) }.ok().map(Process)
    }

    /// The program file it runs from.
    pub fn file(&self) -> Option<PathBuf> {
        apps::image_of(self.0).map(PathBuf::from)
    }

    /// Whether it runs from the program file `exe`.
    pub fn runs_from(&self, exe: &Path) -> bool {
        self.file().is_some_and(|file| same_file(&file, exe))
    }

    /// Waits until it has ended, at most for `wait`. Returns whether it has.
    pub fn ends_within(&self, wait: Duration) -> bool {
        // One less than the value that means "for ever".
        let ms = u32::try_from(wait.as_millis()).map_or(u32::MAX - 1, |ms| ms.min(u32::MAX - 1));
        // SAFETY: the handle is open, and was opened for waiting.
        unsafe { WaitForSingleObject(self.0, ms) == WAIT_OBJECT_0 }
    }
}

impl Drop for Process {
    fn drop(&mut self) {
        // SAFETY: our own handle, closed once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Whether two paths name the same file. The file system is asked, so that other capitals, a short name
/// or a second way to the same folder make no difference. If it cannot say, the paths are compared.
pub fn same_file(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a.to_string_lossy().to_lowercase() == b.to_string_lossy().to_lowercase(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::{Command, Stdio};

    #[test]
    fn a_name_can_be_claimed_once_and_asking_about_it_does_not_keep_it() {
        let name = crate::util::wide(&format!("Local\\WowOS.Test.Instance.{}", std::process::id()));
        let name = PCWSTR(name.as_ptr());
        assert!(!is_taken(name), "nobody has claimed it");
        let first = claim_name(name).expect("it was free");
        assert!(is_taken(name));
        assert!(claim_name(name).is_none(), "the second one is told that it is taken");
        // The copy that had it ends. Had the look or the refused claim kept a handle, it would stay taken.
        // SAFETY: closes the handle of the claim, as the system does at the end of the process.
        unsafe { CloseHandle(first.0).expect("the claim's handle is open") };
        assert!(!is_taken(name), "nothing of ours keeps the name");
        let again = claim_name(name).expect("it is free again");
        // SAFETY: as above.
        unsafe { CloseHandle(again.0).expect("the claim's handle is open") };
    }

    #[test]
    fn a_claim_can_be_let_go_while_the_process_still_runs() {
        let name = crate::util::wide(&format!("Local\\WowOS.Test.Release.{}", std::process::id()));
        let name = PCWSTR(name.as_ptr());
        let claimed = AtomicIsize::new(claim_name(name).expect("it was free").0.0 as isize);
        assert!(is_taken(name));
        release_claim(&claimed);
        assert!(!is_taken(name), "another copy can start");
        // Once more, or without a claim, is nothing.
        release_claim(&claimed);
        assert!(!is_taken(name));
    }

    #[test]
    fn a_process_is_known_by_its_file_however_the_path_is_written() {
        let own = std::env::current_exe().expect("a test knows its file");
        let us = Process::open(std::process::id()).expect("we may look at ourselves");
        assert!(us.runs_from(&own));
        assert!(us.file().is_some_and(|file| same_file(&file, &own)));
        assert!(us.runs_from(Path::new(&own.to_string_lossy().to_uppercase())), "capitals do not matter");
        let around = own.parent().expect("it is in a folder").join("..").join(own.parent().unwrap().file_name().unwrap());
        assert!(us.runs_from(&around.join(own.file_name().unwrap())), "nor does a detour");
        // The same name in another folder is another program.
        assert!(!us.runs_from(&std::env::temp_dir().join(own.file_name().unwrap())));
        assert!(!us.runs_from(own.parent().unwrap()));
        assert!(!us.ends_within(Duration::ZERO), "we are still here");
    }

    #[test]
    fn the_end_of_a_process_is_noticed() {
        // This test program again, which prints the names of its tests and ends.
        let own = std::env::current_exe().expect("a test knows its file");
        let mut child = Command::new(&own).arg("--list").stdout(Stdio::null()).stderr(Stdio::null()).spawn().expect("it starts");
        let process = Process::open(child.id()).expect("we may look at a process we started");
        assert!(process.runs_from(&own));
        assert!(process.ends_within(Duration::from_secs(20)), "it ends by itself");
        assert!(process.ends_within(Duration::ZERO), "and stays ended");
        let _ = child.wait();
    }
}
