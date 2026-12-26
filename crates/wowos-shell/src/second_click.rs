//! The second click of a double click, kept from what is behind a window that went away at the first.
//!
//! A click on a file, an app or a result opens it, and the window it was in closes. Many people double-click such things out of
//! habit. The second click would then go to whatever is behind: it would bring that in front of what was just opened, or press
//! something in it. So a small window that nobody sees stands under the pointer for as long as Windows waits for a second click. It
//! takes that click and goes.

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Input::KeyboardAndMouse::{GetDoubleClickTime, ReleaseCapture, SetCapture};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, HWND_TOPMOST, IDC_ARROW, KillTimer, LoadCursorW, MA_NOACTIVATE, RegisterClassExW, SW_HIDE,
    SWP_NOACTIVATE, SWP_NOOWNERZORDER, SWP_SHOWWINDOW, SetTimer, SetWindowPos, ShowWindow, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEACTIVATE,
    WM_TIMER, WNDCLASSEXW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP,
};
use windows::core::{PCWSTR, w};

use crate::surface;
use crate::util::{hwnd, hwnd_id};

const CLASS: PCWSTR = w!("WowOSSecondClick");
/// How far it reaches from the pointer, either way, in pixels. The hand moves a little between two clicks.
const REACH: i32 = 20;
/// The timer after which it goes, and how long it waits for the button to come up again, milliseconds.
const OVER: usize = 1;
const LONGEST_PRESS: u32 = 2000;

/// How often it was put under the pointer, and how many clicks it has taken. For the report.
static SET: AtomicU64 = AtomicU64::new(0);
static TAKEN: AtomicU64 = AtomicU64::new(0);

thread_local! {
    /// The window, made when it is first needed. It belongs to the thread that made it.
    static WINDOW: Cell<isize> = const { Cell::new(0) };
}

/// Takes the next click if it comes where the pointer is now and soon enough to be the second of a double click. Only for a thread
/// that has its messages handled, and always the same one.
pub fn keep() {
    if let Some(at) = surface::cursor() {
        keep_at(at);
    }
}

/// How often [`keep`] has stood ready, and how many clicks it has taken.
pub fn counts() -> (u64, u64) {
    (SET.load(Ordering::Relaxed), TAKEN.load(Ordering::Relaxed))
}

fn keep_at((x, y): (i32, i32)) {
    let Some(window) = window() else { return };
    // SAFETY: plain calls on our own window. It is shown without becoming the active one.
    unsafe {
        let show = SWP_NOACTIVATE | SWP_NOOWNERZORDER | SWP_SHOWWINDOW;
        let _ = SetWindowPos(window, Some(HWND_TOPMOST), x - REACH, y - REACH, 2 * REACH, 2 * REACH, show);
        if SetTimer(Some(window), OVER, GetDoubleClickTime(), None) == 0 {
            // Nothing would put it away again.
            let _ = ShowWindow(window, SW_HIDE);
            return;
        }
    }
    SET.fetch_add(1, Ordering::Relaxed);
}

fn window() -> Option<HWND> {
    let made = WINDOW.get();
    if made != 0 {
        return Some(hwnd(made));
    }
    // SAFETY: registers a class whose procedure lives as long as the program, and makes one window of it. Registering it a second time
    // (from another thread, in a test) fails and changes nothing.
    let window = unsafe {
        let instance = GetModuleHandleW(None).ok()?;
        let class = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            lpfnWndProc: Some(procedure),
            hInstance: instance.into(),
            hCursor: LoadCursorW(None, IDC_ARROW).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&class);
        // With no surface of its own to draw on it is not seen at all, and it is hit by the mouse all the same.
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_NOREDIRECTIONBITMAP;
        CreateWindowExW(ex, CLASS, w!(""), WS_POPUP, 0, 0, 0, 0, None, None, Some(instance.into()), None)
    };
    match window {
        Ok(window) => {
            WINDOW.set(hwnd_id(window));
            Some(window)
        }
        Err(error) => {
            log::warn!("second click: no window to take it ({error})");
            None
        }
    }
}

fn go(window: HWND) {
    // SAFETY: plain calls on our own window.
    unsafe {
        let _ = KillTimer(Some(window), OVER);
        let _ = ShowWindow(window, SW_HIDE);
    }
}

unsafe extern "system" fn procedure(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    match message {
        // It never becomes the active window: what was opened is to have the keyboard.
        WM_MOUSEACTIVATE => return LRESULT(MA_NOACTIVATE as isize),
        WM_LBUTTONDOWN => {
            TAKEN.fetch_add(1, Ordering::Relaxed);
            log::debug!("second click: taken");
            // The release is its own too, wherever the pointer is by then.
            // SAFETY: plain calls on our own window.
            unsafe {
                SetCapture(window);
                SetTimer(Some(window), OVER, LONGEST_PRESS, None);
            }
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            // SAFETY: gives back what was taken above.
            let _ = unsafe { ReleaseCapture() };
            go(window);
            return LRESULT(0);
        }
        WM_TIMER if wparam.0 == OVER => {
            go(window);
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: passes on what Windows handed this procedure.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::POINT;
    use windows::Win32::UI::WindowsAndMessaging::{
        DispatchMessageW, GWL_EXSTYLE, GetForegroundWindow, GetWindowLongPtrW, MSG, PM_REMOVE, PeekMessageW, SendMessageW, WindowFromPoint,
    };

    use super::*;

    /// Off every display, where nobody can meet it.
    const AWAY: (i32, i32) = (-20_000, -20_000);

    /// Handles this thread's messages until `done`, for at most so long. Whether it was done.
    fn pump(most: Duration, done: impl Fn() -> bool) -> bool {
        let start = Instant::now();
        while start.elapsed() < most {
            if done() {
                return true;
            }
            let mut message = MSG::default();
            // SAFETY: the usual loop, for this thread's own windows.
            unsafe {
                while PeekMessageW(&mut message, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&message);
                }
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        done()
    }

    fn patience() -> Duration {
        // SAFETY: plain query.
        Duration::from_millis(u64::from(unsafe { GetDoubleClickTime() }))
    }

    #[test]
    fn it_goes_when_no_second_click_comes() {
        keep_at(AWAY);
        let window = window().unwrap();
        assert!(surface::is_visible(window));
        let place = surface::bounds(window);
        assert_eq!((place.left, place.top, place.width(), place.height()), (-20_020, -20_020, 40, 40));
        // Nothing sees it: no button in the taskbar, no Alt+Tab, no surface; and it never takes the keyboard.
        // SAFETY: plain query on our own window.
        let ex = unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) } as u32;
        for bit in [WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP, WS_EX_TOPMOST] {
            assert_ne!(ex & bit.0, 0, "{bit:?}");
        }
        // SAFETY: plain query.
        assert_ne!(unsafe { GetForegroundWindow() }, window);
        let start = Instant::now();
        assert!(pump(patience() + Duration::from_secs(2), || !surface::is_visible(window)));
        assert!(start.elapsed() + Duration::from_millis(60) >= patience(), "gone after {:?}", start.elapsed());
    }

    #[test]
    fn it_takes_one_click_and_goes_with_the_release() {
        keep_at(AWAY);
        let window = window().unwrap();
        let taken = || TAKEN.load(Ordering::Relaxed);
        let before = taken();
        // The message that a press on it is, sent by hand: no mouse is moved or pressed for this.
        let send = |message| {
            // SAFETY: a message to our own window on its own thread.
            unsafe { SendMessageW(window, message, None, None) }
        };
        assert_eq!(send(WM_MOUSEACTIVATE).0, MA_NOACTIVATE as isize);
        send(WM_LBUTTONDOWN);
        // Held for longer than a second click may take to come.
        assert!(!pump(patience() + Duration::from_millis(150), || !surface::is_visible(window)), "it waits for the release");
        send(WM_LBUTTONUP);
        assert!(!surface::is_visible(window));
        assert!(taken() > before);
        // It is the same window the next time.
        keep_at(AWAY);
        assert!(surface::is_visible(window));
        assert_eq!(super::window().unwrap(), window);
        go(window);
    }

    /// Puts it under the real pointer for a moment. Nothing is clicked.
    #[test]
    #[ignore = "shows an unseen window under the pointer for half a second"]
    fn it_is_what_a_click_at_the_pointer_would_hit() {
        let (x, y) = surface::cursor().expect("a pointer");
        keep();
        let window = window().unwrap();
        // SAFETY: plain query.
        let hit = || unsafe { WindowFromPoint(POINT { x, y }) };
        assert_eq!(hit(), window);
        assert!(pump(patience() + Duration::from_secs(2), || !surface::is_visible(window)));
        assert_ne!(hit(), window);
    }
}
