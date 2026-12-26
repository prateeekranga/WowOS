//! Small helpers for calling Windows.

use std::ffi::c_void;

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
use windows::core::PWSTR;

/// A string as Windows wants it: UTF-16 with a terminating zero.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// Reads UTF-16 up to the first zero, or to the end of the buffer.
pub fn from_wide(buf: &[u16]) -> String {
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..end])
}

/// Copies a string that Windows allocated with the COM allocator, then frees it.
///
/// # Safety
/// `p` must be null or a zero-terminated string from `CoTaskMemAlloc` that nobody else frees.
pub unsafe fn take_pwstr(p: PWSTR) -> String {
    if p.is_null() {
        return String::new();
    }
    // SAFETY: the caller promises a valid zero-terminated string that we own.
    unsafe {
        let s = String::from_utf16_lossy(p.as_wide());
        CoTaskMemFree(Some(p.0 as *const c_void));
        s
    }
}

/// Window handles travel through the rest of the program as plain integers.
pub fn hwnd(id: isize) -> HWND {
    HWND(id as *mut c_void)
}

pub fn hwnd_id(h: HWND) -> isize {
    h.0 as isize
}

/// Ends this process now, from any thread, with nothing run on the way out.
///
/// This is the last resort of the watchdog. `std::process::exit` ends in `ExitProcess`, which
/// stops every other thread first and then runs the detach code of every loaded library under the
/// loader lock; if some thread is stuck inside a library that holds that lock, `ExitProcess`
/// itself never finishes, and a helper thread meant to rescue it is already gone. Asking Windows
/// to terminate the process directly has no such step. Nothing is lost by skipping the tidying:
/// the log is not buffered, settings are written by rename, the web engine's processes end when
/// their host does, and the guard waits on this process.
pub fn terminate_self(code: u32) -> ! {
    // SAFETY: `GetCurrentProcess` is a pseudo handle that needs no closing; terminating it ends
    // this process, so on success nothing after the call runs.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), code) };
    // Only reached if Windows refused, which it does not do for a process's own handle.
    std::process::exit(code as i32)
}
