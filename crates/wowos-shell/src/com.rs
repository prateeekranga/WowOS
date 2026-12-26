//! COM start-up for a thread, and what else a thread that asks the shell about files needs.

use windows::Win32::System::Com::{
    COINIT, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, COINIT_MULTITHREADED, CoInitializeEx, CoUninitialize,
};
use windows::Win32::System::Ole::{OleInitialize, OleUninitialize};
use windows::core::BOOL;

// Declared here because the part of the `windows` crate that holds it is not one of the enabled ones.
windows::core::link!("kernel32.dll" "system" fn SetThreadErrorMode(new: u32, old: *mut u32) -> BOOL);

/// Hard errors (no disk in the drive) and files that cannot be found are answered with an error code.
const NO_BOXES: u32 = 0x0001 | 0x8000;

/// Keeps Windows from putting up a box of its own when this thread looks at a drive with nothing in it
/// ("There is no disk in the drive"): the box would wait for a click while the thread waits for the
/// box. The call that was made fails instead, which the code that made it deals with. Set for the
/// thread and not for the program: every program started from here would inherit a setting of the program's.
fn no_boxes() {
    // SAFETY: a plain call that changes this thread's own setting; the old one is not asked for.
    let _ = unsafe { SetThreadErrorMode(NO_BOXES, std::ptr::null_mut()) };
}

/// What a thread that calls `ShellExecuteExW` sets up: a single-threaded apartment, with the old
/// DDE way of talking to programs left out. It is the recipe the documentation gives for a thread that
/// has no message loop and ends soon after the call, and it keeps Windows from starting a helper thread
/// of its own to answer for a program that has no window yet.
pub const SHELL_EXECUTE: COINIT = COINIT(COINIT_APARTMENTTHREADED.0 | COINIT_DISABLE_OLE1DDE.0);

/// Keeps COM initialised on the current thread until dropped. A thread that takes one is one that asks
/// the shell about files, so it also gets no boxes of Windows' own (`no_boxes`), for good.
pub struct ComGuard {
    owns: bool,
}

impl ComGuard {
    /// For a thread that owns windows and runs a message loop.
    pub fn apartment() -> Self {
        no_boxes();
        // SAFETY: plain call; the matching CoUninitialize happens in Drop on the same thread.
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        Self { owns: hr.is_ok() }
    }

    /// For a thread that hands something to Windows with `ShellExecuteExW` (see [`SHELL_EXECUTE`]).
    pub fn for_shell_execute() -> Self {
        no_boxes();
        // SAFETY: as above.
        let hr = unsafe { CoInitializeEx(None, SHELL_EXECUTE) };
        Self { owns: hr.is_ok() }
    }

    /// For worker threads with no message loop.
    pub fn multithreaded() -> Self {
        no_boxes();
        // SAFETY: as above.
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self { owns: hr.is_ok() }
    }
}

/// Keeps OLE, which is COM and drag and drop, set up on the current thread until dropped. The thread is a single-threaded
/// apartment and must run a message loop: that is how the calls of other programs reach what it registers.
pub struct OleGuard;

impl OleGuard {
    /// None when the thread was already set up another way.
    pub fn new() -> Option<Self> {
        no_boxes();
        // SAFETY: plain call; the matching OleUninitialize happens in Drop on the same thread, and only after a success.
        unsafe { OleInitialize(None) }.ok().map(|()| Self)
    }
}

impl Drop for OleGuard {
    fn drop(&mut self) {
        // SAFETY: balances the successful OleInitialize made by this guard on this thread.
        unsafe { OleUninitialize() };
    }
}

impl Drop for ComGuard {
    fn drop(&mut self) {
        // A failed initialise (for example a thread already set up the other way) must not be
        // balanced with an uninitialise.
        if self.owns {
            // SAFETY: balances the successful CoInitializeEx made by this guard on this thread.
            unsafe { CoUninitialize() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shell_execute_apartment_is_single_threaded_without_the_old_dde() {
        assert_eq!(SHELL_EXECUTE.0, 0x2 | 0x4);
        assert_ne!(SHELL_EXECUTE.0 & COINIT_APARTMENTTHREADED.0, 0);
        assert_ne!(SHELL_EXECUTE.0 & COINIT_DISABLE_OLE1DDE.0, 0);
        assert_eq!(SHELL_EXECUTE.0 & COINIT_MULTITHREADED.0, 0);
    }

    #[test]
    fn a_thread_that_takes_com_gets_no_boxes_from_windows_and_the_program_is_left_alone() {
        windows::core::link!("kernel32.dll" "system" fn GetThreadErrorMode() -> u32);
        for take in [ComGuard::apartment, ComGuard::for_shell_execute, ComGuard::multithreaded] {
            let mode = std::thread::spawn(move || {
                let _com = take();
                // SAFETY: a plain call that only reads.
                unsafe { GetThreadErrorMode() }
            });
            assert_eq!(mode.join().expect("the thread ends") & NO_BOXES, NO_BOXES);
        }
        // A setting of the program's would be handed on to every program started from it. Read here and not asked for: the shell
        // changes the program's for a moment while another test asks it something.
        let code = include_str!("com.rs").split("#[cfg(test)]").next().unwrap_or_default();
        assert!(code.contains("SetThreadErrorMode(") && !code.contains(concat!("Set", "ErrorMode(")));
    }

    #[test]
    fn a_thread_can_take_the_shell_apartment_and_give_it_back() {
        // On a thread of its own: the test thread's own set-up is not touched.
        std::thread::spawn(|| {
            let guard = ComGuard::for_shell_execute();
            assert!(guard.owns, "a fresh thread takes the apartment");
            drop(guard);
        })
        .join()
        .expect("the thread ends");
    }
}
