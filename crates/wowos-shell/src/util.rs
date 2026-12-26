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

/// A path with every short name in it (`RUNNER~1`) written out, for the tests that compare a path
/// of their own making with the one the Shell answers with.
///
/// The Shell always answers with the long names. `std::env::temp_dir()` repeats what `TEMP` says,
/// and Windows puts a short name there when the account's name has more than eight letters: so it
/// is on GitHub's machines (`runneradmin`), where such a comparison failed for no fault of the code.
/// A path that Windows cannot look up is returned as it came.
#[cfg(test)]
pub(crate) fn written_out(path: &std::path::Path) -> std::path::PathBuf {
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use windows::Win32::Storage::FileSystem::GetLongPathNameW;
    use windows::core::PCWSTR;

    let short: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
    let mut long = vec![0u16; short.len() + 1024];
    // SAFETY: `short` ends with a zero and lives through the call; `long` is ours for its whole length.
    let length = unsafe { GetLongPathNameW(PCWSTR(short.as_ptr()), Some(&mut long)) } as usize;
    // Zero: not found. More than there is room for: the length it would have needed, nothing written.
    if length == 0 || length > long.len() {
        return path.to_path_buf();
    }
    std::ffi::OsString::from_wide(&long[..length]).into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::os::windows::ffi::{OsStrExt, OsStringExt};
    use std::path::{Path, PathBuf};
    use windows::Win32::Storage::FileSystem::GetShortPathNameW;
    use windows::core::PCWSTR;

    /// The same path in short names, where the drive keeps any; else as it came.
    fn shortened(path: &Path) -> PathBuf {
        let long: Vec<u16> = path.as_os_str().encode_wide().chain(std::iter::once(0)).collect();
        let mut short = vec![0u16; long.len() + 16];
        // SAFETY: `long` ends with a zero; `short` is ours for its whole length.
        let length = unsafe { GetShortPathNameW(PCWSTR(long.as_ptr()), Some(&mut short)) } as usize;
        if length == 0 || length > short.len() {
            return path.to_path_buf();
        }
        std::ffi::OsString::from_wide(&short[..length]).into()
    }

    #[test]
    fn a_path_is_written_out_in_long_names_and_one_that_is_not_there_stays() {
        let name = format!("wowos-util-{}-a long folder name", std::process::id());
        let dir = std::env::temp_dir().join(&name);
        std::fs::create_dir_all(&dir).unwrap();
        let long = written_out(&dir);
        assert!(long.is_dir(), "{long:?}");
        assert!(long.ends_with(&name), "{long:?}");
        assert_eq!(written_out(&long), long, "twice gives the same");
        // On a drive that keeps short names this one has no space in it; on one that does not, it is `long` again.
        let short = shortened(&long);
        assert!(short.is_dir(), "{short:?}");
        // Capitals are not compared: Windows does not tell them apart, and only looked-up names get the disk's.
        let lower = |path: &Path| path.to_string_lossy().to_lowercase();
        assert_eq!(lower(&written_out(&short)), lower(&long), "from {short:?}");
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(written_out(&dir), dir, "nothing to look up any more");
    }
}
