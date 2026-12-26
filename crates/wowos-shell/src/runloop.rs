//! A message loop for the thread that owns the shell's hidden windows.

use std::time::{Duration, Instant};

use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, MSG, MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, PM_REMOVE, PeekMessageW, PostThreadMessageW,
    QS_ALLINPUT, TranslateMessage, WM_QUIT,
};

use windows::Win32::Foundation::{LPARAM, WPARAM};

/// The id of the calling thread, for [`quit`].
pub fn current_thread() -> u32 {
    // SAFETY: plain call.
    unsafe { GetCurrentThreadId() }
}

/// Asks the message loop of another thread to end.
pub fn quit(thread: u32) {
    // SAFETY: posting to a thread id; fails harmlessly if the thread is gone.
    let _ = unsafe { PostThreadMessageW(thread, WM_QUIT, WPARAM(0), LPARAM(0)) };
}

/// Handles messages on this thread until it is asked to quit, or for `limit` if one is given.
/// Returns true if it ended because of a quit request.
pub fn run(limit: Option<Duration>) -> bool {
    let deadline = limit.map(|l| Instant::now() + l);
    let mut message = MSG::default();
    loop {
        // SAFETY: `message` is a valid MSG for the calls that fill and read it.
        unsafe {
            while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                if message.message == WM_QUIT {
                    return true;
                }
                let _ = TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let wait = match deadline {
                Some(deadline) => {
                    let left = deadline.saturating_duration_since(Instant::now());
                    if left.is_zero() {
                        return false;
                    }
                    left.as_millis().min(u32::MAX as u128 - 1) as u32
                }
                None => u32::MAX,
            };
            MsgWaitForMultipleObjectsEx(None, wait, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        }
    }
}
