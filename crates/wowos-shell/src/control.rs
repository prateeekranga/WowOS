//! Acting on other apps' windows: bringing them forward, minimising, closing, arranging, starting.
//!
//! Requests are posted rather than sent wherever possible, so an app that has stopped responding
//! cannot make the shell wait for it. Minimising and closing only post. Bringing a window forward,
//! moving it and keeping it on top call into the other app's thread, so they refuse a window that
//! Windows has already marked as not responding; callers still run them off the interface thread.

use std::ffi::c_void;
use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WPARAM};
use windows::core::BOOL;
use windows::Win32::Graphics::Dwm::{DWMWA_EXTENDED_FRAME_BOUNDS, DwmGetWindowAttribute};
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
use windows::Win32::System::Threading::{
    AttachThreadInput, GetCurrentProcessId, GetCurrentThreadId, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION,
    PROCESS_TERMINATE, TerminateProcess,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL,
    VK_F1, VK_F24, VK_LCONTROL, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RSHIFT, VK_SHIFT,
};
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    ILFree, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC, SHELLEXECUTEINFOW, SHOpenFolderAndSelectItems, SHParseDisplayName, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::{
    BringWindowToTop, EnumChildWindows, EnumWindows, FindWindowW, GW_OWNER, GWL_EXSTYLE, GetForegroundWindow, GetWindow,
    GetWindowLongPtrW, GetWindowPlacement, GetWindowRect, GetWindowThreadProcessId, HWND_NOTOPMOST, HWND_TOPMOST,
    IsHungAppWindow, IsIconic, IsWindow, IsZoomed, PostMessageW, SC_CLOSE, SC_MAXIMIZE, SC_MINIMIZE, SC_RESTORE, SW_RESTORE,
    SW_SHOWNOACTIVATE, SW_SHOWNORMAL, SWP_ASYNCWINDOWPOS, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
    SWP_NOZORDER, SetForegroundWindow, SetWindowPlacement, SetWindowPos, ShowWindowAsync, WINDOWPLACEMENT,
    WINDOWPLACEMENT_FLAGS, WM_COMMAND, WM_SYSCOMMAND, WPF_RESTORETOMAXIMIZED, WS_EX_TOPMOST,
};
use windows::core::{HSTRING, PCWSTR, w};

use crate::apps::{Host, apps_folder_path, host_of, image_of, image_path};
use crate::displays::{self, Display};
use crate::geometry::PxRect;
use crate::keys::MASK_KEY;
use crate::tracker::window_class;

/// Marks key presses made by us, so that our own keyboard hook lets them through untouched.
pub const INJECTED_TAG: usize = 0x4F52_4945;

fn alive(window: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { IsWindow(Some(window)).as_bool() }
}

/// Whether Windows has already marked the window as not responding (after about five seconds).
/// Calls that go into its thread would wait for it, so they are not made.
fn is_hung(window: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { IsHungAppWindow(window).as_bool() }
}

fn system_command(window: HWND, command: u32) {
    // A null handle would post a thread message to this very thread. A number that is not a
    // window must never reach PostMessageW either: the broadcast handle 0xFFFF would send the
    // command to every top-level window of the session.
    if window.0.is_null() || !alive(window) {
        return;
    }
    // SAFETY: posting to a window handle; fails harmlessly if the window is gone.
    let _ = unsafe { PostMessageW(Some(window), WM_SYSCOMMAND, WPARAM(command as usize), LPARAM(0)) };
}

fn key(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: 0,
                dwFlags: if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) },
                time: 0,
                dwExtraInfo: INJECTED_TAG,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    // SAFETY: the slice is valid and the size given is that of one element.
    unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
}

fn foreground() -> HWND {
    // SAFETY: plain query.
    unsafe { GetForegroundWindow() }
}

/// How long a window has to arrive at the front once Windows has agreed to put it there.
const ARRIVAL: Duration = Duration::from_millis(100);

/// Whether a window is in front. If Windows `agreed` to put it there it is given a moment, because a
/// window that is being restored, or whose program is busy, is not there at once.
fn arrived(window: HWND, agreed: bool) -> bool {
    let until = Instant::now() + ARRIVAL;
    while foreground() != window {
        if !agreed || is_hung(window) || Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(3));
    }
    true
}

/// Brings a window to the front and gives it the keyboard. Returns whether it worked.
///
/// Windows refuses this to background programs in many situations, so there are three attempts,
/// each more insistent than the last. The second and third call into the other app's thread, so
/// a window that is not responding gets the first attempt only. Run it off the interface thread.
pub fn activate(window: HWND) -> bool {
    if !alive(window) {
        return false;
    }
    // SAFETY: calls on window handles and thread ids, all tolerant of stale values.
    unsafe {
        if IsIconic(window).as_bool() {
            let _ = ShowWindowAsync(window, SW_RESTORE);
        }
        if arrived(window, SetForegroundWindow(window).as_bool()) {
            return true;
        }
        log::debug!("activate: the first attempt was refused");
        // Nothing below helps a window that is not listening, and each step could wait for it.
        if is_hung(window) {
            return false;
        }

        // Borrow the right from whichever thread owns the foreground now.
        let front = foreground();
        let ours = GetCurrentThreadId();
        let theirs = if front.is_invalid() { 0 } else { GetWindowThreadProcessId(front, None) };
        if theirs != 0 && theirs != ours && !IsHungAppWindow(front).as_bool() && AttachThreadInput(ours, theirs, true).as_bool()
        {
            let _ = BringWindowToTop(window);
            let agreed = SetForegroundWindow(window).as_bool();
            let _ = AttachThreadInput(ours, theirs, false);
            if arrived(window, agreed) {
                return true;
            }
        }

        // A key press from us makes us the program that last received input, which lifts the
        // refusal. Alt alone, pressed and released, would light the menu bar of the app that had
        // the keyboard; a key that means nothing typed in between stops that.
        send(&[key(VK_MENU, false), key(MASK_KEY, false), key(MASK_KEY, true), key(VK_MENU, true)]);
        arrived(window, SetForegroundWindow(window).as_bool())
    }
}

/// Where a window is on the virtual screen as a person sees it, without the invisible border around it. For a minimised one, about
/// where it would come back to. `None` when it has gone.
pub fn seen_at(window: HWND) -> Option<PxRect> {
    if is_minimized(window) {
        return comes_back_to(window);
    }
    let mut outer = RECT::default();
    // SAFETY: `outer` is valid for the call.
    unsafe { GetWindowRect(window, &mut outer) }.ok()?;
    let (l, t, r, b) = hidden_border(window);
    Some(PxRect::new(outer.left + l, outer.top + t, outer.right - r, outer.bottom - b))
}

/// Where a minimised window would be if it were brought back.
fn comes_back_to(window: HWND) -> Option<PxRect> {
    let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    // SAFETY: `placement` is valid for the call and its length is set.
    unsafe { GetWindowPlacement(window, &mut placement) }.ok()?;
    // Windows names the display it was on, though it is on none now.
    let display = display_of(window);
    let maximised = placement.flags.contains(WPF_RESTORETOMAXIMIZED);
    Some(match display {
        Some(display) if maximised => display.work,
        // The place is counted from the corner of the usable area, not of the display.
        Some(display) => PxRect::from(placement.rcNormalPosition).offset(display.work.left - display.bounds.left, display.work.top - display.bounds.top),
        None => placement.rcNormalPosition.into(),
    })
}

/// The windows on screen from front to back.
fn stacking_order() -> Vec<isize> {
    unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
        // SAFETY: `list` is the vector passed to EnumWindows below, alive for the whole call.
        unsafe { (*(list.0 as *mut Vec<isize>)).push(window.0 as isize) };
        BOOL(1)
    }
    let mut order: Vec<isize> = Vec::with_capacity(256);
    // SAFETY: the callback only touches the vector, which outlives the call.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut order as *mut Vec<isize> as isize)) };
    order
}

/// Of some windows, the first in the order of `nearest_first`. Used to pick which of an app's windows to bring
/// forward: the one the person used most recently.
pub fn frontmost_of(windows: &[isize]) -> Option<isize> {
    nearest_first(windows).first().or(windows.first()).copied()
}

/// Of some windows, those that exist, from front to back; then the minimised ones, in the same order. A person who asks for an app
/// wants what they left on the screen before what they put away, and a minimised window can still be the nearest one.
pub fn nearest_first(windows: &[isize]) -> Vec<isize> {
    let (away, there): (Vec<isize>, Vec<isize>) =
        stacking_order().into_iter().filter(|w| windows.contains(w)).partition(|w| is_minimized(HWND(*w as *mut c_void)));
    [there, away].concat()
}

/// Puts a window in front of the others and leaves the keyboard where it is: for one that something is being dragged to, while
/// the program the drag began in must keep the keyboard. A minimised one comes back as it was, maximised or not. Returns
/// whether Windows took the request. Takes some hundredths of a second, so it is for a thread of its own; what it asks for is
/// posted to the window's thread, which it never waits for.
///
/// A program in the background may not put a window above the one in front, but it may make one stay above all others. So the
/// window is made that, and at once an ordinary one again, which leaves it in front of the ordinary ones. What belongs to it
/// (its dialogs) comes along, as it must: a dialog behind its window makes a program look stuck. Those that the program itself
/// keeps above all others lose that on the way, and are given it back.
pub fn raise(window: HWND) -> bool {
    if !alive(window) || is_hung(window) {
        return false;
    }
    if is_minimized(window) {
        // SAFETY: plain call that only asks; it tolerates a window that has gone.
        let _ = unsafe { ShowWindowAsync(window, SW_SHOWNOACTIVATE) };
    }
    if is_topmost(window) {
        return restack(window, HWND_TOPMOST);
    }
    let kept = kept_above(window);
    if !restack(window, HWND_TOPMOST) {
        return false;
    }
    // Another window that joins or leaves those above all others at this very moment can put this one on the wrong side of
    // the line (seen in a test with two threads). It would stay above everything for as long as it is open, so it is looked at.
    for _ in 0..RAISE_TRIES {
        restack(window, HWND_NOTOPMOST);
        std::thread::sleep(RAISE_PAUSE);
        if !is_topmost(window) {
            break;
        }
    }
    for other in kept {
        restack(other, HWND_TOPMOST);
    }
    true
}

/// How often a raised window is asked to be an ordinary one again, and how long it has for that each time.
const RAISE_TRIES: usize = 6;
const RAISE_PAUSE: Duration = Duration::from_millis(25);

/// The windows that belong to `window`, or to one that does, and are kept above all others.
fn kept_above(window: HWND) -> Vec<HWND> {
    /// More than one inside the other is rare; the limit is against a ring, which Windows does not allow.
    const DEEPEST: usize = 8;
    let belongs = |other: HWND| {
        let mut at = other;
        (0..DEEPEST).any(|_| {
            // SAFETY: plain query; none, or a window that has gone, is an error.
            at = unsafe { GetWindow(at, GW_OWNER) }.unwrap_or_default();
            at == window
        })
    };
    stacking_order().into_iter().map(|other| HWND(other as *mut c_void)).filter(|other| is_topmost(*other) && belongs(*other)).collect()
}

/// Asks for a window, with those that belong to it, to be put at another place in the stack. The request is posted to the
/// window's thread, which nobody waits for. False when Windows refused it: a program that runs as administrator is not ours to
/// move about.
fn restack(window: HWND, after: HWND) -> bool {
    // SAFETY: a call on a window handle, which tolerates one that has gone.
    unsafe { SetWindowPos(window, Some(after), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS) }.is_ok()
}

/// The process a window belongs to.
pub fn process_of(window: HWND) -> Option<u32> {
    let mut pid = 0u32;
    // SAFETY: `pid` is valid for the call.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    (pid != 0).then_some(pid)
}

pub fn minimize(window: HWND) {
    system_command(window, SC_MINIMIZE);
}

pub fn close(window: HWND) {
    system_command(window, SC_CLOSE);
}

pub fn is_minimized(window: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { IsIconic(window).as_bool() }
}

pub fn is_topmost(window: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST.0 != 0 }
}

/// Keeps a window above others, or stops doing so. Returns the state it asked for: the request
/// is handed to the window's own thread and has not been carried out yet when this returns, so
/// asking the window again would report the old state. A window that is gone or not responding
/// is left alone, and the state it is in now is returned. The windows that belong to it go with it: a dialog that is open
/// must stay in front of its window.
pub fn toggle_topmost(window: HWND) -> bool {
    if !alive(window) || is_hung(window) {
        return is_topmost(window);
    }
    let on = !is_topmost(window);
    restack(window, if on { HWND_TOPMOST } else { HWND_NOTOPMOST });
    on
}

/// Ends a program without asking it. Unsaved work in it is lost. Returns whether it was ended.
///
/// Never the shell's own process (the one behind File Explorer's windows), the Store frame host,
/// a Windows process, this program, or process 0 and 4, whoever asks: those are refused here as a
/// last line of defence, whatever the caller worked out. The program is looked at through the
/// same handle that is then used to end it, so even a process id that has been given to another
/// program since the caller looked is never one of those.
///
/// What this does NOT promise: that the process is the one the caller meant. An id that has gone
/// to some other ordinary program in the meantime is ended. Against that the caller must look
/// again, window to process (`process_behind`), after the person has answered and just before it
/// calls this: a window that is gone has no process, so an id that outlived its program is not
/// found. That leaves the microseconds between that look and the open below, which nothing here
/// closes.
pub fn terminate(pid: u32) -> bool {
    // SAFETY: plain query.
    if pid == 0 || pid == 4 || pid == unsafe { GetCurrentProcessId() } {
        return false;
    }
    // SAFETY: the handle is checked and closed.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_TERMINATE | PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            return false;
        };
        // A program whose file cannot be read is not one we can vouch for.
        let ordinary = image_of(process).is_some_and(|exe| host_of(&exe) == Host::No);
        let done = ordinary && TerminateProcess(process, 1).is_ok();
        let _ = CloseHandle(process);
        done
    }
}

/// What stands behind a window, for the question "may Force Quit end its process?".
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Behind {
    /// An ordinary program. Ending this process ends this app's windows and nothing that the
    /// desktop itself needs (though other apps may have a window in it: see [`sharing`]).
    Program(u32),
    /// The shell, the Store frame host or Windows itself: the window can be asked to close, the
    /// process is never ended.
    Protected,
    /// We could not tell: the window is gone, or Windows refuses to say (an app running with more
    /// rights). Treated like `Protected`.
    Unknown,
    /// This program's own process.
    Ours,
}

/// The pure part of [`process_behind`]: what a process id and its program file amount to. The own
/// process is decided first, so it is `Ours` even when its file cannot be read.
pub(crate) fn verdict(pid: u32, own: u32, exe: Option<&str>) -> Behind {
    match exe {
        _ if pid == own => Behind::Ours,
        None => Behind::Unknown,
        Some(exe) if host_of(exe) != Host::No => Behind::Protected,
        Some(_) => Behind::Program(pid),
    }
}

/// The process that really runs a window. For the frame of a Store app that is the process of
/// its `CoreWindow` child, not the frame host that draws the frame and serves every Store app.
/// A frame whose child cannot be found (a suspended app, or one that is minimised) is `Unknown`.
pub fn process_behind(window: HWND) -> Behind {
    // SAFETY: plain query.
    let own = unsafe { GetCurrentProcessId() };
    let Some(pid) = process_of(window) else { return Behind::Unknown };
    let exe = image_path(pid);
    if exe.as_deref().map(host_of) == Some(Host::StoreFrames) {
        return match store_app_process(window, pid) {
            Some(real) => verdict(real, own, image_path(real).as_deref()),
            None => Behind::Unknown,
        };
    }
    verdict(pid, own, exe.as_deref())
}

/// The process of the first child window of class `Windows.UI.Core.CoreWindow` that does not
/// belong to the frame host itself: the Store app that fills the frame.
fn store_app_process(frame: HWND, host_pid: u32) -> Option<u32> {
    struct Search {
        host_pid: u32,
        found: Option<u32>,
    }
    unsafe extern "system" fn visit(child: HWND, state: LPARAM) -> BOOL {
        // SAFETY: `state` is the `Search` passed to EnumChildWindows below, alive for the whole call.
        let search = unsafe { &mut *(state.0 as *mut Search) };
        if window_class(child) == "Windows.UI.Core.CoreWindow"
            && let Some(pid) = process_of(child).filter(|pid| *pid != search.host_pid)
        {
            search.found = Some(pid);
            return BOOL(0);
        }
        BOOL(1)
    }
    let mut search = Search { host_pid, found: None };
    // SAFETY: the callback only touches `search`, which outlives the call.
    let _ = unsafe { EnumChildWindows(Some(frame), Some(visit), LPARAM(&mut search as *mut Search as isize)) };
    search.found
}

/// What Force Quit would do to one app's windows.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Plan {
    /// Processes to end, each once.
    pub end: Vec<u32>,
    /// Windows to ask politely to close instead, because the process behind them may not be ended.
    pub close: Vec<isize>,
}

/// Sorts an app's windows, each with what stands behind it, into processes to end and windows to
/// close. A process behind several windows is listed once; this program's own windows are left out.
pub fn plan(windows: &[(isize, Behind)]) -> Plan {
    let mut plan = Plan::default();
    for &(window, behind) in windows {
        match behind {
            Behind::Program(pid) if !plan.end.contains(&pid) => plan.end.push(pid),
            Behind::Program(_) | Behind::Ours => {}
            Behind::Protected | Behind::Unknown => plan.close.push(window),
        }
    }
    plan
}

/// The names of other apps that also have a window in one of the processes about to be ended,
/// each once, in the order given. `others` is each other app's name with what stands behind each
/// of its windows. Ending a process ends those windows too, so the person is told.
pub fn sharing(end: &[u32], others: &[(String, Vec<Behind>)]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for (name, behind) in others {
        let shared = behind.iter().any(|b| matches!(b, Behind::Program(pid) if end.contains(pid)));
        if shared && !names.contains(name) {
            names.push(name.clone());
        }
    }
    names
}

/// How to arrange a window on its display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// Fill the display, or go back to the size before.
    Zoom,
    Left,
    Right,
    NextDisplay,
}

impl Arrange {
    pub fn parse(text: &str) -> Option<Arrange> {
        Some(match text {
            "zoom" => Arrange::Zoom,
            "left" => Arrange::Left,
            "right" => Arrange::Right,
            "next-display" => Arrange::NextDisplay,
            _ => return None,
        })
    }
}

/// The half of a work area a window is sent to.
pub(crate) fn half(work: PxRect, left: bool) -> PxRect {
    let middle = work.left + work.width() / 2;
    if left { PxRect::new(work.left, work.top, middle, work.bottom) } else { PxRect::new(middle, work.top, work.right, work.bottom) }
}

/// Where a window goes on another display: the same place and size, in proportion.
pub(crate) fn carried(window: PxRect, from: PxRect, to: PxRect) -> PxRect {
    let fx = to.width() as f64 / from.width().max(1) as f64;
    let fy = to.height() as f64 / from.height().max(1) as f64;
    let width = ((window.width() as f64 * fx).round() as i32).min(to.width());
    let height = ((window.height() as f64 * fy).round() as i32).min(to.height());
    let left = to.left + ((window.left - from.left) as f64 * fx).round() as i32;
    let top = to.top + ((window.top - from.top) as f64 * fy).round() as i32;
    let left = left.clamp(to.left, to.right - width);
    let top = top.clamp(to.top, to.bottom - height);
    PxRect::new(left, top, left + width, top + height)
}

/// The display after the one with handle `from`, going round: `None` when `from` is not in the
/// list (a display was removed, or the list is of another moment) or when there is no other.
pub(crate) fn next_display(all: &[Display], from: isize) -> Option<&Display> {
    if all.len() < 2 {
        return None;
    }
    let index = all.iter().position(|d| d.handle == from)?;
    all.get((index + 1) % all.len())
}

fn display_of(window: HWND) -> Option<Display> {
    // SAFETY: plain query.
    let monitor = unsafe { MonitorFromWindow(window, MONITOR_DEFAULTTONEAREST) };
    displays::all().into_iter().find(|d| d.handle == monitor.0 as isize)
}

/// The invisible resize border Windows adds around a window: (left, top, right, bottom) in pixels.
fn hidden_border(window: HWND) -> (i32, i32, i32, i32) {
    let mut outer = RECT::default();
    let mut seen = RECT::default();
    // SAFETY: both rectangles are valid for the calls and the size passed is the size of one.
    unsafe {
        if GetWindowRect(window, &mut outer).is_err()
            || DwmGetWindowAttribute(
                window,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut seen as *mut RECT).cast::<c_void>(),
                size_of::<RECT>() as u32,
            )
            .is_err()
        {
            return (0, 0, 0, 0);
        }
    }
    (seen.left - outer.left, seen.top - outer.top, outer.right - seen.right, outer.bottom - seen.bottom)
}

fn move_to(window: HWND, target: PxRect) {
    let (l, t, r, b) = hidden_border(window);
    // SAFETY: as above.
    let _ = unsafe {
        SetWindowPos(
            window,
            None,
            target.left - l,
            target.top - t,
            target.width() + l + r,
            target.height() + t + b,
            SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
        )
    };
}

/// Puts a maximised or minimised window back to its ordinary size and place, and waits until it
/// is done. (`ShowWindowAsync` and a posted `SC_RESTORE` only ask: a move made right after them is
/// overtaken when the request is handled, and the window goes back to where it was.) Calls into
/// the window's thread, so it is refused for one that is not responding. Returns whether it worked.
fn restore_now(window: HWND) -> bool {
    if !alive(window) || is_hung(window) {
        return false;
    }
    let mut placement = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    // SAFETY: `placement` is valid for both calls and its length is set.
    unsafe {
        if GetWindowPlacement(window, &mut placement).is_err() {
            return false;
        }
        // No flags: in particular not "restore to maximised", so a window that was maximised and
        // then minimised comes back ordinary, and not "place asynchronously".
        placement.flags = WINDOWPLACEMENT_FLAGS(0);
        placement.showCmd = SW_SHOWNORMAL.0 as u32;
        SetWindowPlacement(window, &placement).is_ok()
    }
}

/// Moves a window to a half of its display, to the next display, or maximises it. Moves are made
/// synchronously, after a synchronous restore, so run it off the interface thread.
pub fn arrange(window: HWND, how: Arrange) {
    if !alive(window) || is_hung(window) {
        return;
    }
    // SAFETY: plain queries.
    let (zoomed, minimized) = unsafe { (IsZoomed(window).as_bool(), IsIconic(window).as_bool()) };
    match how {
        Arrange::Zoom => system_command(window, if zoomed { SC_RESTORE } else { SC_MAXIMIZE }),
        Arrange::Left | Arrange::Right => {
            // A maximised window fills its display, so the display it is on is known now, and if it
            // cannot be found (the displays are changing) nothing is done, not even the restore.
            // A minimised one is parked far off screen, and which display Windows names for that is
            // not to be relied on: ask after it is back.
            let seen_on = if minimized { None } else { display_of(window) };
            if !minimized && seen_on.is_none() {
                return;
            }
            if (zoomed || minimized) && !restore_now(window) {
                return;
            }
            let Some(display) = seen_on.or_else(|| display_of(window)) else { return };
            move_to(window, half(display.work, how == Arrange::Left));
        }
        Arrange::NextDisplay => {
            let all = displays::all();
            if all.len() < 2 {
                return;
            }
            let seen_on = if minimized { None } else { display_of(window) };
            if !minimized && seen_on.is_none() {
                return;
            }
            // A maximised window has to be restored to move, and a minimised one to be seen at all;
            // a maximised one is maximised again where it lands.
            if (zoomed || minimized) && !restore_now(window) {
                return;
            }
            let Some(from) = seen_on.or_else(|| display_of(window)) else { return };
            // The display it is on may have gone since the list was made: then there is no "next",
            // and the window is left where it is, not sent to whichever display comes second.
            let Some(to) = next_display(&all, from.handle) else { return };
            // Read after the restore: before it, this is the whole display, or the parked place.
            let mut rect = RECT::default();
            // SAFETY: `rect` is valid for the call.
            if unsafe { GetWindowRect(window, &mut rect) }.is_err() {
                return;
            }
            let (l, t, r, b) = hidden_border(window);
            let seen = PxRect::new(rect.left + l, rect.top + t, rect.right - r, rect.bottom - b);
            move_to(window, carried(seen, from.work, to.work));
            if zoomed {
                // Posted after a move that has already happened, so the window is maximised on
                // the display where it now sits.
                system_command(window, SC_MAXIMIZE);
            }
        }
    }
}

/// The error number Windows gives when no program is registered for a kind of file.
pub const NO_ASSOCIATION: u32 = 1155;

/// The error number of a call that was not made because there was nothing to call.
pub const NOTHING_TO_TRY: u32 = 0;

/// The error number of a call that the person ended: they said no when Windows asked them, for consent
/// to run a program as an administrator or before a file from the internet is opened. Nothing went
/// wrong, and there is nothing to tell them that they did not just decide themselves.
pub const DECLINED: u32 = 1223;

/// The number reported when Windows says no more than that it failed.
const UNKNOWN_FAILURE: u32 = u32::MAX;

/// The Win32 error number inside an `HRESULT` of the form Windows makes of one (`0x8007` and the
/// number), or the whole code when it is another kind.
pub(crate) fn win32_code(hresult: i32) -> u32 {
    let code = hresult as u32;
    if code >> 16 == 0x8007 { code & 0xFFFF } else { code }
}

/// The number to report for a failed `ShellExecuteExW`: the error Windows set, or, when it set none,
/// what the call left in `hInstApp` by the old convention (values up to 32 are errors; 31 is "no
/// program is registered for this kind of file").
fn failure_code(hresult: i32, inst_app: usize) -> u32 {
    match win32_code(hresult) {
        0 => match inst_app {
            31 => NO_ASSOCIATION,
            1..=32 => inst_app as u32,
            _ => UNKNOWN_FAILURE,
        },
        code => code,
    }
}

/// The folder of an item that is named by its full path; none for anything else (a name, an address).
fn folder_of(target: &str) -> Option<&str> {
    let (folder, _) = target.rsplit_once('\\')?;
    // On a server the first folder there is belongs to a share: the server alone is none.
    let on_server = folder.strip_prefix(r"\\").is_some_and(|rest| rest.contains('\\'));
    if !on_server && target.chars().nth(1) != Some(':') {
        return None;
    }
    // The root of a drive is `C:\`: `C:` alone would mean wherever that drive was last.
    if folder.ends_with(':') { target.get(..folder.len() + 1) } else { Some(folder) }
}

/// The folder of a program that is named by the full path of its file; none for anything else, a document too.
fn program_folder(target: &str) -> Option<&str> {
    folder_of(target).filter(|_| target.to_ascii_lowercase().ends_with(".exe"))
}

/// Hands `target` to Windows the way a double click does. `verb` is the action to ask for; none means the
/// default one of the kind of item, which is what a double click does. Waits for Windows, so it is only
/// for a thread that nobody waits for and that has taken COM (`ComGuard::for_shell_execute`).
///
/// `SEE_MASK_NOASYNC` and `SEE_MASK_FLAG_NO_UI` are the flags the documentation gives for a thread that
/// has no message loop and ends soon after the call: Windows then finishes the work before it returns
/// and puts up no box of its own ("Windows cannot find ...") that would wait for a click on a thread
/// nobody sees. What went wrong is the number.
///
/// What is started starts in `folder`. Without one it would start in the folder this program was started in, and keep that
/// folder in use for as long as it runs: nobody could move or delete it.
fn execute(target: &str, arguments: Option<&str>, verb: PCWSTR, folder: Option<&str>) -> Result<(), u32> {
    let folder = folder.map(HSTRING::from);
    let folder = folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr()));
    let target = HSTRING::from(target);
    let arguments = arguments.map(HSTRING::from);
    let arguments = arguments.as_ref().map_or(PCWSTR::null(), |a| PCWSTR(a.as_ptr()));
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        lpVerb: verb,
        lpFile: PCWSTR(target.as_ptr()),
        lpParameters: arguments,
        lpDirectory: folder,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // SAFETY: `info` is filled in as the call needs (its size, the flags, the strings) and the strings
    // outlive the call; nothing it returns is kept (no process handle was asked for).
    match unsafe { ShellExecuteExW(&mut info) } {
        Ok(()) => Ok(()),
        Err(error) => Err(failure_code(error.code().0, info.hInstApp.0 as usize)),
    }
}

/// Starts an app, or asks a running one for another window, by the first of its addresses that works:
/// the one its entry in the list of installed apps gives (`listed`, which keeps the shortcut's own
/// arguments and folder), its identifier, its program file. The error number of the last try when none
/// did; `NOTHING_TO_TRY` when there was no address at all.
pub fn start_app(listed: Option<&str>, aumid: Option<&str>, exe: Option<&str>) -> Result<(), u32> {
    let identifier = aumid.map(apps_folder_path);
    first_that_settles([listed, identifier.as_deref(), exe].into_iter().flatten(), open_code)
}

/// Asks with one address after another until one settles it: it was taken, or the person said no when
/// Windows asked them (another address of the same program would only ask them the same thing again).
/// An address that was tried is not tried twice: the list's address of a packaged app is often its
/// identifier.
fn first_that_settles<'a>(addresses: impl Iterator<Item = &'a str>, mut ask: impl FnMut(&str) -> Result<(), u32>) -> Result<(), u32> {
    let mut tried: Vec<&str> = Vec::new();
    let mut last = Err(NOTHING_TO_TRY);
    for address in addresses {
        if tried.iter().any(|before| before.eq_ignore_ascii_case(address)) {
            continue;
        }
        tried.push(address);
        last = ask(address);
        if matches!(last, Ok(()) | Err(DECLINED)) {
            break;
        }
    }
    last
}

/// Opens a program, a folder, a web address or a settings page, asking for the action `open`. A program starts in its own folder.
pub fn open_code(target: &str) -> Result<(), u32> {
    execute(target, None, w!("open"), program_folder(target))
}

/// Opens a file, a folder, a web address or a settings page with whatever handles it.
pub fn open(target: &str) -> bool {
    open_code(target).is_ok()
}

/// Opens an item with what Windows has registered as the default for it, as a double click does. No
/// action is named: a document that has no `open` action but another default still opens. The program that opens a document
/// starts in the document's folder, as it does from File Explorer.
pub fn open_default(target: &str) -> Result<(), u32> {
    execute(target, None, PCWSTR::null(), folder_of(target))
}

/// Starts a program with arguments.
pub fn run(program: &str, arguments: &str) -> bool {
    run_code(program, arguments).is_ok()
}

/// The same, with the error number when Windows said no. Windows passes on up to 32,767 characters, the program's own
/// path included, and refuses more.
pub fn run_code(program: &str, arguments: &str) -> Result<(), u32> {
    execute(program, Some(arguments), w!("open"), program_folder(program))
}

/// A list of item ids that Windows made for a path, given back when dropped.
pub(crate) struct ItemList(*mut ITEMIDLIST);

impl ItemList {
    /// The list for the item at `path`, or the error number. Windows looks at the path: that can wait for a server.
    pub(crate) fn of(path: &str) -> Result<ItemList, u32> {
        let wide = HSTRING::from(path);
        let mut list: *mut ITEMIDLIST = std::ptr::null_mut();
        // SAFETY: `wide` is a valid, NUL-ended wide string that lives past the call; `list` is where the
        // list is put, and is read only when the call says it succeeded.
        unsafe { SHParseDisplayName(&wide, None::<&IBindCtx>, &mut list, 0, None) }.map_err(|error| win32_code(error.code().0))?;
        Ok(ItemList(list))
    }

    /// The list itself, for a call. It lives as long as `self`.
    pub(crate) fn as_ptr(&self) -> *const ITEMIDLIST {
        self.0
    }
}

impl Drop for ItemList {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the list was made by `SHParseDisplayName`, which is given back with `ILFree`, and
            // it is given back once: this is the only owner.
            unsafe { ILFree(Some(self.0 as *const ITEMIDLIST)) };
        }
    }
}

/// Opens the folder an item is in and selects the item there, as "Show in folder" does. The error
/// number when Windows cannot. It asks the shell and is for a thread nobody waits for with COM taken.
pub fn reveal(path: &str) -> Result<(), u32> {
    let list = ItemList::of(path)?;
    // SAFETY: `list` is the full list of the item itself, which is what a call with no items to pick
    // means: the item's parent folder is opened with the item selected. It outlives the call.
    unsafe { SHOpenFolderAndSelectItems(list.as_ptr(), None, 0) }.map_err(|error| win32_code(error.code().0))
}

/// Shows the desktop, or brings the windows back, the way the corner of the taskbar does.
pub fn toggle_desktop() {
    // SAFETY: the class name is a literal; posting fails harmlessly if the taskbar is absent.
    unsafe {
        if let Ok(tray) = FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) {
            // 419 is the taskbar's own command for "show desktop".
            let _ = PostMessageW(Some(tray), WM_COMMAND, WPARAM(419), LPARAM(0));
        }
    }
}

/// A key with modifiers, as written in a menu: "Ctrl+Shift+S".
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Chord {
    pub modifiers: Vec<VIRTUAL_KEY>,
    pub key: VIRTUAL_KEY,
}

impl Chord {
    pub fn parse(text: &str) -> Option<Chord> {
        let mut modifiers = Vec::new();
        let mut key = None;
        for part in text.split('+').map(str::trim) {
            let lower = part.to_ascii_lowercase();
            let modifier = match lower.as_str() {
                "ctrl" | "control" => Some(VK_CONTROL),
                "shift" => Some(VK_SHIFT),
                "alt" => Some(VK_MENU),
                "win" => Some(VK_LWIN),
                _ => None,
            };
            if let Some(m) = modifier {
                modifiers.push(m);
                continue;
            }
            if key.is_some() {
                return None;
            }
            key = Some(VIRTUAL_KEY(match lower.as_str() {
                "plus" => 0xBB,
                "minus" => 0xBD,
                "comma" | "," => 0xBC,
                "period" | "." => 0xBE,
                "space" => 0x20,
                "enter" | "return" => 0x0D,
                "tab" => 0x09,
                "esc" | "escape" => 0x1B,
                "delete" | "del" => 0x2E,
                "backspace" => 0x08,
                "home" => 0x24,
                "end" => 0x23,
                "left" => 0x25,
                "up" => 0x26,
                "right" => 0x27,
                "down" => 0x28,
                other => {
                    let bytes = other.as_bytes();
                    match bytes {
                        [c] if c.is_ascii_lowercase() => c.to_ascii_uppercase() as u16,
                        [c] if c.is_ascii_digit() => *c as u16,
                        [b'f', digits @ ..] if !digits.is_empty() => {
                            let n: u16 = std::str::from_utf8(digits).ok()?.parse().ok()?;
                            if !(1..=24).contains(&n) {
                                return None;
                            }
                            0x70 + n - 1
                        }
                        _ => return None,
                    }
                }
            }));
        }
        key.map(|key| Chord { modifiers, key })
    }

    /// Types the chord into whichever window has the keyboard.
    pub fn send(&self) {
        let mut inputs = Vec::with_capacity(self.modifiers.len() * 2 + 2);
        inputs.extend(self.modifiers.iter().map(|m| key(*m, false)));
        inputs.push(key(self.key, false));
        inputs.push(key(self.key, true));
        inputs.extend(self.modifiers.iter().rev().map(|m| key(*m, true)));
        send(&inputs);
    }
}

/// The shortcuts the menus in the pages show (`ui/src/surfaces/bar/menus.ts`: the standard File,
/// Edit, View and Help menus). These are the only chords with a letter, digit or sign that a page
/// may have typed. A page that shows a new one must add it here; a test reads the pages' menus and
/// fails until it is.
pub const MENU_CHORDS: [&str; 19] = [
    "Ctrl+N", "Ctrl+Shift+N", "Ctrl+O", "Ctrl+S", "Ctrl+Shift+S", "Ctrl+P", "Ctrl+W", "Ctrl+Z", "Ctrl+Y", "Ctrl+X",
    "Ctrl+C", "Ctrl+V", "Ctrl+A", "Ctrl+F", "Ctrl+Plus", "Ctrl+Minus", "Ctrl+0", "F11", "F1",
];

/// Whether a page may have this chord typed in its name: a shortcut a menu shows (`MENU_CHORDS`,
/// in any order of its modifiers and any spelling the parser reads), or a function key (F1 to
/// F24), alone or with Ctrl or Shift. Nothing else may be held: never Alt or the Windows key.
///
/// Without that line a page could press Win+R and then type any text by sending bare keys, one
/// call each. Ctrl alone is not enough of a line either: Ctrl+Esc opens Start and Ctrl+Shift+Esc
/// opens Task Manager, each a place to paste into and Ctrl+Enter submits from, and Ctrl+M and
/// Ctrl+J stand for Enter in some programs. So Ctrl opens no more than the chords on the list.
///
/// What this cannot stop: Ctrl+V pastes whatever is on the clipboard, and a page can put text
/// there. Edit > Paste needs the chord, so that route stays: into the window the page chose, but
/// no longer into a program the page opened by a chord of its own.
pub fn page_may_send(chord: &Chord) -> bool {
    // Ctrl and Shift only: not Alt, not the Windows key, and not any other key put in the modifier
    // slot by hand. The parser makes none of those, but the rule does not depend on the parser.
    if !chord.modifiers.iter().all(|m| CTRL.contains(m) || SHIFT.contains(m)) {
        return false;
    }
    if (VK_F1.0..=VK_F24.0).contains(&chord.key.0) {
        return true;
    }
    let shape = |chord: &Chord| {
        let held = |keys: &[VIRTUAL_KEY]| chord.modifiers.iter().any(|m| keys.contains(m));
        (chord.key, held(&CTRL), held(&SHIFT))
    };
    MENU_CHORDS.iter().filter_map(|text| Chord::parse(text)).any(|menu| shape(&menu) == shape(chord))
}

/// The three codes each of Ctrl and Shift can come as: the general one the parser makes, and the
/// left and right ones that a chord built by hand may carry.
const CTRL: [VIRTUAL_KEY; 3] = [VK_CONTROL, VK_LCONTROL, VK_RCONTROL];
const SHIFT: [VIRTUAL_KEY; 3] = [VK_SHIFT, VK_LSHIFT, VK_RSHIFT];

/// Sends a key chord to a window, bringing it to the front first. Only a chord that a page may
/// send (see [`page_may_send`]) goes out: the rule is kept here so that no caller can skip it.
pub fn send_keys(window: Option<HWND>, chord: &str) -> bool {
    let Some(chord) = Chord::parse(chord) else {
        return false;
    };
    if !page_may_send(&chord) {
        log::debug!("refused to send a key chord that a page may not send");
        return false;
    }
    if let Some(window) = window
        && foreground() != window
        && !activate(window)
    {
        return false;
    }
    chord.send();
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LMENU, VK_RMENU, VK_RWIN};

    #[test]
    fn a_window_is_waited_for_only_when_windows_agreed_to_bring_it_and_not_for_long() {
        // A window that does not exist, so it never arrives.
        let gone = HWND(424_242 as *mut c_void);
        let began = Instant::now();
        assert!(!arrived(gone, false));
        assert!(began.elapsed() < ARRIVAL / 2, "refused: nothing to wait for");
        let began = Instant::now();
        assert!(!arrived(gone, true));
        assert!(began.elapsed() >= ARRIVAL && began.elapsed() < ARRIVAL * 5, "agreed: a moment and no more");
    }

    /// Taken by each test that moves windows in the stack: two that do so at once can get in each other's way.
    static STACK: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// A window of the test's own that is never shown: its place in the stack is as real as that of one that is.
    struct Unseen(HWND);

    impl Unseen {
        fn new(owner: Option<&Unseen>) -> Unseen {
            Unseen::with(owner, windows::Win32::UI::WindowsAndMessaging::WS_POPUP)
        }
        fn with(owner: Option<&Unseen>, style: windows::Win32::UI::WindowsAndMessaging::WINDOW_STYLE) -> Unseen {
            use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, WINDOW_EX_STYLE};
            // SAFETY: a window of a class that Windows brings, owned by a live window or none.
            let window = unsafe {
                CreateWindowExW(WINDOW_EX_STYLE(0), w!("Static"), w!(""), style, 0, 0, 10, 10, owner.map(|o| o.0), None, None, None)
            };
            Unseen(window.unwrap())
        }
        fn put(&self, after: HWND) {
            assert!(restack(self.0, after));
        }
        fn is_above(&self, other: &Unseen) -> bool {
            let order = stacking_order();
            let place = |w: &Unseen| order.iter().position(|o| *o == w.0.0 as isize).unwrap();
            place(self) < place(other)
        }
    }

    impl Drop for Unseen {
        fn drop(&mut self) {
            // SAFETY: made by this thread and destroyed once.
            let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::DestroyWindow(self.0) };
        }
    }

    #[test]
    fn a_window_that_is_kept_on_top_keeps_its_open_dialog_in_front_of_it() {
        let _turn = STACK.lock().unwrap_or_else(|e| e.into_inner());
        let window = Unseen::new(None);
        let dialog = Unseen::new(Some(&window));
        assert!(dialog.is_above(&window));
        assert!(toggle_topmost(window.0));
        assert!(is_topmost(window.0) && is_topmost(dialog.0));
        assert!(dialog.is_above(&window), "kept on top");
        assert!(!toggle_topmost(window.0));
        assert!(!is_topmost(window.0) && !is_topmost(dialog.0));
        assert!(dialog.is_above(&window), "and no longer");
    }

    #[test]
    fn a_window_is_raised_with_its_dialogs_and_what_was_above_all_others_stays_so() {
        let _turn = STACK.lock().unwrap_or_else(|e| e.into_inner());
        let window = Unseen::new(None);
        let (dialog, palette) = (Unseen::new(Some(&window)), Unseen::new(Some(&window)));
        let of_the_dialog = Unseen::new(Some(&dialog));
        palette.put(HWND_TOPMOST);
        of_the_dialog.put(HWND_TOPMOST);
        let other = Unseen::new(None);
        other.put(HWND_TOPMOST);
        other.put(HWND_NOTOPMOST);
        assert!(other.is_above(&window) && other.is_above(&dialog));
        assert_eq!(kept_above(window.0).len(), 2, "its own and its dialog's");
        assert!(kept_above(other.0).is_empty());

        assert!(raise(window.0));
        assert!(window.is_above(&other) && dialog.is_above(&window));
        assert!(!is_topmost(window.0) && !is_topmost(dialog.0), "ordinary windows still");
        assert!(is_topmost(palette.0) && is_topmost(of_the_dialog.0));

        // One that is kept above all others stays that.
        assert!(raise(palette.0) && is_topmost(palette.0));
        // Raising the other puts it in front again.
        assert!(raise(other.0) && other.is_above(&window));
        assert!(!raise(HWND(424_242 as *mut c_void)), "a window that does not exist");
    }

    #[test]
    fn windows_are_told_in_the_order_they_have_on_the_screen() {
        let _turn = STACK.lock().unwrap_or_else(|e| e.into_inner());
        let (first, second, third) = (Unseen::new(None), Unseen::new(None), Unseen::new(None));
        for window in [&third, &second, &first] {
            window.put(HWND_TOPMOST);
            window.put(HWND_NOTOPMOST);
        }
        let id = |w: &Unseen| w.0.0 as isize;
        assert_eq!(nearest_first(&[id(&second), 424_242, id(&third), id(&first)]), [id(&first), id(&second), id(&third)]);
        assert!(nearest_first(&[]).is_empty());
        assert_eq!(frontmost_of(&[id(&third), id(&second)]), Some(id(&second)));
        assert_eq!(frontmost_of(&[424_242]), Some(424_242), "none that is known to exist: the first that was named");
        assert_eq!(frontmost_of(&[]), None);
    }

    #[test]
    fn a_window_that_was_put_away_comes_after_those_on_the_screen() {
        use windows::Win32::UI::WindowsAndMessaging::{WS_MINIMIZE, WS_POPUP};
        let _turn = STACK.lock().unwrap_or_else(|e| e.into_inner());
        let (near, far) = (Unseen::new(None), Unseen::new(None));
        let (away, away_too) = (Unseen::with(None, WS_POPUP | WS_MINIMIZE), Unseen::with(None, WS_POPUP | WS_MINIMIZE));
        for window in [&away_too, &far, &near, &away] {
            window.put(HWND_TOPMOST);
            window.put(HWND_NOTOPMOST);
        }
        let id = |w: &Unseen| w.0.0 as isize;
        assert!(away.is_above(&near) && is_minimized(away.0), "the nearest of all is one that is minimised");
        assert_eq!(nearest_first(&[id(&away_too), id(&near), id(&away), id(&far)]), [id(&near), id(&far), id(&away), id(&away_too)]);
        assert_eq!(frontmost_of(&[id(&away), id(&far)]), Some(id(&far)));
        assert_eq!(frontmost_of(&[id(&away_too), id(&away)]), Some(id(&away)), "all are put away: the one used last");
    }

    #[test]
    fn a_windows_error_inside_an_hresult_is_read_out_and_another_code_is_kept_whole() {
        // HRESULT_FROM_WIN32(2), (5) and (1155).
        assert_eq!(win32_code(0x8007_0002_u32 as i32), 2);
        assert_eq!(win32_code(0x8007_0005_u32 as i32), 5);
        assert_eq!(win32_code(0x8007_0483_u32 as i32), NO_ASSOCIATION);
        // E_FAIL and E_INVALIDARG are not Win32 errors: the whole number.
        assert_eq!(win32_code(0x8000_4005_u32 as i32), 0x8000_4005);
        assert_eq!(win32_code(0), 0);
    }

    #[test]
    fn a_failed_call_that_set_no_error_reports_what_the_old_convention_left() {
        // An error that Windows set wins over what the old field holds.
        assert_eq!(failure_code(0x8007_0002_u32 as i32, 31), 2);
        // No error set: the field decides. 31 is "no program for this kind of file".
        assert_eq!(failure_code(0, 31), NO_ASSOCIATION);
        assert_eq!(failure_code(0, 2), 2);
        assert_eq!(failure_code(0, 32), 32);
        // Nothing to go by: still a number, and never the "nothing to try" one.
        assert_eq!(failure_code(0, 0), UNKNOWN_FAILURE);
        assert_eq!(failure_code(0, 33), UNKNOWN_FAILURE);
        assert_eq!(failure_code(0, usize::MAX), UNKNOWN_FAILURE);
        assert_ne!(UNKNOWN_FAILURE, NOTHING_TO_TRY);
    }

    #[test]
    fn a_start_with_no_address_has_nothing_to_try() {
        assert_eq!(start_app(None, None, None), Err(NOTHING_TO_TRY));
        assert_ne!(DECLINED, NOTHING_TO_TRY);
        // HRESULT_FROM_WIN32(1223), which is what the call leaves when the consent box is closed with "No".
        assert_eq!(win32_code(0x8007_04C7_u32 as i32), DECLINED);
    }

    /// Tries `addresses` with the given answers in turn; gives the end and the addresses that were asked with.
    fn tried(addresses: &[&str], answers: &[Result<(), u32>]) -> (Result<(), u32>, Vec<String>) {
        let mut asked = Vec::new();
        let mut answers = answers.iter();
        let end = first_that_settles(addresses.iter().copied(), |address| {
            asked.push(address.to_owned());
            *answers.next().expect("asked more often than there are answers")
        });
        (end, asked)
    }

    #[test]
    fn the_next_address_is_tried_only_when_the_one_before_it_failed() {
        assert_eq!(tried(&["a", "b", "c"], &[Ok(())]), (Ok(()), vec!["a".into()]));
        assert_eq!(tried(&["a", "b", "c"], &[Err(2), Ok(())]), (Ok(()), vec!["a".into(), "b".into()]));
        assert_eq!(tried(&["a", "b", "c"], &[Err(2), Err(3), Err(5)]), (Err(5), vec!["a".into(), "b".into(), "c".into()]));
        assert_eq!(tried(&[], &[]), (Err(NOTHING_TO_TRY), vec![]));
    }

    #[test]
    fn a_person_who_said_no_is_not_asked_a_second_time_by_another_address() {
        assert_eq!(tried(&["a", "b", "c"], &[Err(DECLINED)]), (Err(DECLINED), vec!["a".into()]));
        assert_eq!(tried(&["a", "b", "c"], &[Err(2), Err(DECLINED)]), (Err(DECLINED), vec!["a".into(), "b".into()]));
    }

    #[test]
    fn the_same_address_is_not_tried_twice() {
        assert_eq!(tried(&[r"shell:AppsFolder\A!App", r"shell:appsfolder\a!app", "b"], &[Err(2), Err(3)]).1, [r"shell:AppsFolder\A!App", "b"]);
    }

    #[test]
    fn chords_are_read_as_written_in_menus() {
        assert_eq!(Chord::parse("Ctrl+C"), Some(Chord { modifiers: vec![VK_CONTROL], key: VIRTUAL_KEY(b'C' as u16) }));
        assert_eq!(
            Chord::parse("Ctrl+Shift+S"),
            Some(Chord { modifiers: vec![VK_CONTROL, VK_SHIFT], key: VIRTUAL_KEY(b'S' as u16) })
        );
        assert_eq!(Chord::parse("F11"), Some(Chord { modifiers: vec![], key: VIRTUAL_KEY(0x7A) }));
        assert_eq!(Chord::parse("F1"), Some(Chord { modifiers: vec![], key: VIRTUAL_KEY(0x70) }));
        assert_eq!(Chord::parse("Ctrl+Plus"), Some(Chord { modifiers: vec![VK_CONTROL], key: VIRTUAL_KEY(0xBB) }));
        assert_eq!(Chord::parse("Ctrl+0"), Some(Chord { modifiers: vec![VK_CONTROL], key: VIRTUAL_KEY(b'0' as u16) }));
        assert_eq!(Chord::parse("Alt+Space"), Some(Chord { modifiers: vec![VK_MENU], key: VIRTUAL_KEY(0x20) }));
    }

    #[test]
    fn nonsense_is_refused() {
        assert_eq!(Chord::parse("Ctrl"), None);
        assert_eq!(Chord::parse("Ctrl+A+B"), None);
        assert_eq!(Chord::parse("F99"), None);
        assert_eq!(Chord::parse("Hello"), None);
        assert_eq!(Chord::parse(""), None);
    }

    // Which chords a page may send ------------------------------------------------------------------

    fn may_send(text: &str) -> bool {
        page_may_send(&Chord::parse(text).unwrap_or_else(|| panic!("{text} should parse")))
    }

    #[test]
    fn a_page_may_send_the_chords_its_menus_show() {
        // The 19 of bar/menus.ts, spelled as the page spells them.
        assert_eq!(MENU_CHORDS.len(), 19);
        for chord in MENU_CHORDS {
            assert!(may_send(chord), "{chord}");
        }
        // The same chord in another order of its modifiers, or another spelling, is the same chord.
        assert!(may_send("Shift+Ctrl+S"));
        assert!(may_send("ctrl+shift+s"));
        assert!(may_send("Control+C"));
        // Function keys with Shift or Ctrl are of the same kind; so is any function key up to F24.
        assert!(may_send("Shift+F10"));
        assert!(may_send("Ctrl+F5"));
        assert!(may_send("Ctrl+Shift+F12"));
        assert!(may_send("F24"));
    }

    #[test]
    fn every_chord_on_the_list_is_one_the_parser_reads_and_is_listed_once() {
        for (n, text) in MENU_CHORDS.iter().enumerate() {
            assert!(Chord::parse(text).is_some(), "{text} is not a chord");
            assert!(!MENU_CHORDS[..n].contains(text), "{text} is listed twice");
        }
    }

    #[test]
    fn ctrl_is_not_enough_to_open_system_windows_or_submit_text() {
        // Start, Task Manager: places to paste into, which Ctrl+Enter then submits from.
        for chord in ["Ctrl+Esc", "Ctrl+Shift+Esc", "Ctrl+Escape"] {
            assert!(!may_send(chord), "{chord}");
        }
        // Keys that submit, move on or edit in whatever has the keyboard; M and J stand for Enter in some programs.
        for chord in [
            "Ctrl+Enter", "Ctrl+Shift+Enter", "Ctrl+Return", "Ctrl+Tab", "Ctrl+Shift+Tab", "Ctrl+Space", "Ctrl+Delete",
            "Ctrl+Backspace", "Ctrl+M", "Ctrl+J", "Ctrl+Home", "Ctrl+End", "Ctrl+Left", "Ctrl+Up",
        ] {
            assert!(!may_send(chord), "{chord}");
        }
        // Other Ctrl shortcuts that no menu shows, and a menu chord with a modifier it does not have.
        for chord in ["Ctrl+K", "Ctrl+L", "Ctrl+R", "Ctrl+T", "Ctrl+D", "Ctrl+Shift+Z", "Ctrl+Shift+C", "Ctrl+Shift+Plus", "Ctrl+Shift+0", "Shift+S", "Shift+N"] {
            assert!(!may_send(chord), "{chord}");
        }
        // Not even a chord on the list, when it carries more than the list says.
        assert!(!may_send("Ctrl+Alt+S"));
        assert!(!may_send("Win+Ctrl+S"));
    }

    #[test]
    fn a_page_may_not_open_run_or_type_text() {
        // The Run dialog, then bare keys: the route the rule exists to close.
        assert!(!may_send("Win+R"));
        assert!(!may_send("Win+Ctrl+D"));
        assert!(!may_send("Win+Shift+Right"));
        assert!(!may_send("Alt+F4"));
        assert!(!may_send("Alt+Space"));
        assert!(!may_send("Ctrl+Alt+Delete"));
        assert!(!may_send("Ctrl+Alt+F1"));
        // Bare keys type text.
        assert!(!may_send("R"));
        assert!(!may_send("a"));
        assert!(!may_send("0"));
        assert!(!may_send("Enter"));
        assert!(!may_send("Shift+A"));
        assert!(!may_send("Shift+Tab"));
    }

    #[test]
    fn the_rule_does_not_depend_on_how_a_chord_was_parsed() {
        let ctrl_c = |modifiers: Vec<VIRTUAL_KEY>, key: VIRTUAL_KEY| Chord { modifiers, key };
        assert!(page_may_send(&ctrl_c(vec![VK_LCONTROL], VIRTUAL_KEY(b'C' as u16))));
        assert!(page_may_send(&ctrl_c(vec![VK_RCONTROL, VK_SHIFT], VIRTUAL_KEY(b'S' as u16))));
        assert!(page_may_send(&ctrl_c(vec![VK_LSHIFT, VK_RCONTROL], VIRTUAL_KEY(b'S' as u16))));
        // The left and right Shift are Shift, so Ctrl+Shift+C is no more on the list than before.
        assert!(!page_may_send(&ctrl_c(vec![VK_RCONTROL, VK_RSHIFT], VIRTUAL_KEY(b'C' as u16))));
        // Some other key in the place of a modifier is not allowed to ride along.
        assert!(!page_may_send(&ctrl_c(vec![VK_CONTROL, VIRTUAL_KEY(0x0D)], VIRTUAL_KEY(b'C' as u16))));
        assert!(!page_may_send(&ctrl_c(vec![VIRTUAL_KEY(0x1B), VK_CONTROL], VIRTUAL_KEY(b'C' as u16))));
        assert!(!page_may_send(&ctrl_c(vec![VK_CONTROL, VK_RWIN], VIRTUAL_KEY(b'D' as u16))));
        assert!(!page_may_send(&ctrl_c(vec![VK_CONTROL, VK_LMENU], VIRTUAL_KEY(b'D' as u16))));
        assert!(!page_may_send(&ctrl_c(vec![VK_CONTROL], VK_LWIN)));
        assert!(!page_may_send(&ctrl_c(vec![VK_CONTROL], VK_RMENU)));
        assert!(!page_may_send(&ctrl_c(vec![], VK_CONTROL)));
        // Just outside the function keys.
        assert!(!page_may_send(&ctrl_c(vec![], VIRTUAL_KEY(VK_F1.0 - 1))));
        assert!(!page_may_send(&ctrl_c(vec![], VIRTUAL_KEY(VK_F24.0 + 1))));
    }

    /// The chords written in a page's source: `'keys:CHORD'` ids, `key(t('..'), 'CHORD')` entries
    /// and `chord: 'CHORD'` arguments.
    fn chords_in(source: &str) -> Vec<String> {
        let mut found = Vec::new();
        for line in source.lines() {
            let mut rest = line;
            while let Some(at) = rest.find("'keys:") {
                rest = &rest[at + "'keys:".len()..];
                found.extend(rest.split('\'').next().map(str::to_string));
            }
            if let Some(at) = line.find("chord: '") {
                found.extend(line[at + "chord: '".len()..].split('\'').next().map(str::to_string));
            }
            if line.contains("key(t(") {
                // The last quoted text on the line is the chord.
                let parts: Vec<&str> = line.split('\'').collect();
                if parts.len() >= 4 {
                    found.push(parts[parts.len() - 2].to_string());
                }
            }
        }
        found
    }

    #[test]
    fn the_chord_scanner_reads_the_forms_the_menus_use() {
        let source = "key(t('file.new'), 'Ctrl+N'),\n{ id: 'keys:F1', label: t('help.appHelp', { name: n }), hint: 'F1' },\ninvoke('send_keys', { chord: 'Ctrl+K', window });";
        assert_eq!(chords_in(source), ["Ctrl+N", "F1", "Ctrl+K"]);
    }

    #[test]
    fn every_chord_the_menus_in_the_pages_send_is_allowed() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../ui/src/surfaces");
        let mut seen = Vec::new();
        for file in ["bar/menus.ts", "dock/menus.ts"] {
            let Ok(source) = std::fs::read_to_string(root.join(file)) else {
                eprintln!("{file} is not here; its chords were not checked");
                continue;
            };
            for chord in chords_in(&source) {
                assert!(
                    Chord::parse(&chord).is_some_and(|c| page_may_send(&c)),
                    "{file} sends {chord}, which pages may not send"
                );
                seen.push(chord);
            }
        }
        // The scan must have found something where the file exists, or it proves nothing.
        if root.join("bar/menus.ts").exists() {
            assert!(seen.iter().any(|c| c == "Ctrl+C") && seen.iter().any(|c| c == "F11"), "found {seen:?}");
        }
    }

    // What Force Quit may end -----------------------------------------------------------------------

    #[test]
    fn a_process_is_judged_by_its_id_and_its_program() {
        let own = 100;
        // The own process wins even when its program cannot be read.
        assert_eq!(verdict(own, own, None), Behind::Ours);
        assert_eq!(verdict(own, own, Some(r"C:\Apps\wowos.exe")), Behind::Ours);
        assert_eq!(verdict(own, own, Some(r"C:\Windows\explorer.exe")), Behind::Ours);
        // No program: it cannot be vouched for.
        assert_eq!(verdict(7, own, None), Behind::Unknown);
        // The shell, the frame host and Windows are never ended.
        assert_eq!(verdict(7, own, Some(r"C:\Windows\explorer.exe")), Behind::Protected);
        assert_eq!(verdict(7, own, Some(r"C:\Windows\System32\ApplicationFrameHost.exe")), Behind::Protected);
        assert_eq!(verdict(7, own, Some(r"C:\Windows\System32\svchost.exe")), Behind::Protected);
        // Anything else may be.
        assert_eq!(verdict(7, own, Some(r"C:\Apps\notes.exe")), Behind::Program(7));
        assert_eq!(verdict(7, own, Some(r"C:\Tools\notexplorer.exe")), Behind::Program(7));
    }

    #[test]
    fn a_plan_ends_each_process_once_and_closes_what_it_may_not_end() {
        let plan = plan(&[
            (1, Behind::Program(7)),
            (2, Behind::Program(7)),
            (3, Behind::Program(9)),
            (4, Behind::Protected),
            (5, Behind::Unknown),
            (6, Behind::Ours),
        ]);
        assert_eq!(plan, Plan { end: vec![7, 9], close: vec![4, 5] });
    }

    #[test]
    fn a_plan_with_nothing_to_end_only_closes() {
        let plan = plan(&[(1, Behind::Protected), (2, Behind::Protected)]);
        assert!(plan.end.is_empty());
        assert_eq!(plan.close, vec![1, 2]);
        assert_eq!(super::plan(&[]), Plan::default());
        assert_eq!(super::plan(&[(1, Behind::Ours)]), Plan::default());
    }

    #[test]
    fn the_apps_that_share_a_process_are_named_once() {
        let others = vec![
            ("Mail".to_string(), vec![Behind::Program(7), Behind::Program(7)]),
            ("Maps".to_string(), vec![Behind::Program(8)]),
            ("Files".to_string(), vec![Behind::Protected]),
            ("Calendar".to_string(), vec![Behind::Unknown, Behind::Program(9)]),
        ];
        // Only the app with a window in a process about to end is named, however many windows it has there.
        assert_eq!(sharing(&[7], &others), ["Mail"]);
        assert_eq!(sharing(&[7, 9], &others), ["Mail", "Calendar"]);
        assert!(sharing(&[], &others).is_empty());
        assert!(sharing(&[7], &[]).is_empty());
        // A name that appears twice (two apps called alike) is listed once.
        let twins = vec![("Mail".to_string(), vec![Behind::Program(7)]), ("Mail".to_string(), vec![Behind::Program(7)])];
        assert_eq!(sharing(&[7], &twins), ["Mail"]);
    }

    #[test]
    fn the_programs_own_process_and_the_system_are_never_ended() {
        // SAFETY: plain query.
        let own = unsafe { GetCurrentProcessId() };
        assert!(!terminate(own));
        assert!(!terminate(0));
        assert!(!terminate(4));
    }

    #[test]
    fn an_ordinary_program_is_ended() {
        use std::process::{Command, Stdio};
        // A child of the test that does nothing but wait: proves the happy path of `terminate`
        // (the look at its program and the kill through one handle), which the refusals above do not.
        let Ok(mut child) = Command::new("ping").args(["-n", "30", "127.0.0.1"]).stdout(Stdio::null()).stderr(Stdio::null()).spawn()
        else {
            eprintln!("ping is not here; terminate was not tried on a live process");
            return;
        };
        let ended = terminate(child.id());
        if !ended {
            let _ = child.kill();
        }
        let status = child.wait().expect("the child can be waited for");
        assert!(ended, "terminate refused an ordinary program");
        assert_eq!(status.code(), Some(1));
    }

    #[test]
    fn what_stands_behind_nothing_is_unknown() {
        assert_eq!(process_behind(HWND(std::ptr::null_mut())), Behind::Unknown);
        assert_eq!(process_behind(HWND(0xFFFF as *mut c_void)), Behind::Unknown);
    }

    /// Looks at the real session; prints counts only, never a name.
    #[test]
    #[ignore = "needs the real desktop: Explorer running, and a Store app open to be of use"]
    fn live_the_shell_and_store_frames_are_never_taken_for_ordinary_programs() {
        unsafe extern "system" fn collect(window: HWND, list: LPARAM) -> BOOL {
            // SAFETY: `list` is the vector passed to EnumWindows below, alive for the whole call.
            unsafe { (*(list.0 as *mut Vec<HWND>)).push(window) };
            BOOL(1)
        }
        // The taskbar always belongs to the shell's process.
        // SAFETY: the class name is a literal.
        if let Ok(tray) = unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) } {
            assert_eq!(process_behind(tray), Behind::Protected, "the taskbar is the shell's");
        } else {
            eprintln!("no taskbar in this session");
        }

        let mut all: Vec<HWND> = Vec::new();
        // SAFETY: the callback only touches the vector, which outlives the call.
        let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut all as *mut Vec<HWND> as isize)) };
        let (mut frames, mut with_child, mut shell_windows, mut unknown_frames, mut other_frames) = (0, 0, 0, 0, 0);
        for window in all {
            match window_class(window).as_str() {
                "ApplicationFrameWindow" => {
                    frames += 1;
                    let Some(host) = process_of(window) else { continue };
                    if image_path(host).as_deref().map(host_of) != Some(Host::StoreFrames) {
                        // Seen on a recent Windows 11 build: a frame that the shell's own process hosts.
                        other_frames += 1;
                        assert_ne!(process_behind(window), Behind::Program(host), "a host is never a program");
                        continue;
                    }
                    match process_behind(window) {
                        Behind::Program(pid) => {
                            with_child += 1;
                            assert_ne!(pid, host, "a frame must never stand for the frame host");
                            assert_eq!(Some(pid), store_app_process(window, host));
                        }
                        Behind::Unknown => unknown_frames += 1,
                        other => assert_eq!(other, Behind::Protected, "a frame is never ours"),
                    }
                }
                "CabinetWClass" => {
                    shell_windows += 1;
                    assert_eq!(process_behind(window), Behind::Protected, "File Explorer windows are the shell's");
                }
                _ => {}
            }
        }
        eprintln!(
            "frames: {frames} ({with_child} of the frame host with a core window child, {unknown_frames} of it unknown, {other_frames} hosted elsewhere); explorer windows: {shell_windows}"
        );
    }

    #[test]
    fn a_program_starts_in_its_own_folder_and_one_that_opens_a_document_in_the_documents() {
        assert_eq!(program_folder(r"C:\Program Files\Thing\Thing.exe"), Some(r"C:\Program Files\Thing"));
        assert_eq!(program_folder(r"\\server\share\tools\Thing.EXE"), Some(r"\\server\share\tools"));
        // In the root of a drive the folder keeps its backslash.
        assert_eq!(program_folder(r"D:\thing.exe"), Some(r"D:\"));
        for other in ["explorer.exe", "https://example.com/a.exe", r"C:\Users\Me\letter.docx", r"shell:AppsFolder\A.B_c!App", r"C:\Users\Me", "", r"\thing.exe", "C:"] {
            assert_eq!(program_folder(other), None, "{other}");
        }
        assert_eq!(folder_of(r"C:\Users\Me\letter.docx"), Some(r"C:\Users\Me"));
        assert_eq!(folder_of(r"\\server\share\letter"), Some(r"\\server\share"));
        assert_eq!(folder_of(r"E:\letter.txt"), Some(r"E:\"));
        for other in ["letter.docx", "https://example.com/a", r"shell:AppsFolder\A.B_c!App", "ms-settings:display", "", r"\letter", "C:", r"\\server\share", r"\\server"] {
            assert_eq!(folder_of(other), None, "{other}");
        }
    }

    #[test]
    fn a_window_that_is_not_one_is_left_alone() {
        // Neither the null handle nor the broadcast handle may reach PostMessageW.
        assert!(!alive(HWND(std::ptr::null_mut())));
        assert!(!alive(HWND(0xFFFF as *mut c_void)));
        system_command(HWND(std::ptr::null_mut()), SC_CLOSE);
        system_command(HWND(0xFFFF as *mut c_void), SC_CLOSE);
        assert!(!activate(HWND(0xFFFF as *mut c_void)));
        assert!(!toggle_topmost(HWND(0xFFFF as *mut c_void)));
        arrange(HWND(0xFFFF as *mut c_void), Arrange::Left);
    }

    fn display(handle: isize, left: i32) -> Display {
        let bounds = PxRect::new(left, 0, left + 1000, 800);
        Display { id: format!("d{handle}"), primary: left == 0, scale: 1.0, text: 1.0, bounds, work: bounds, handle }
    }

    #[test]
    fn the_next_display_goes_round_and_is_never_a_guess() {
        let all = [display(11, 0), display(22, 1000), display(33, 2000)];
        assert_eq!(next_display(&all, 11).map(|d| d.handle), Some(22));
        assert_eq!(next_display(&all, 22).map(|d| d.handle), Some(33));
        assert_eq!(next_display(&all, 33).map(|d| d.handle), Some(11), "the last goes back to the first");
        // A display that is not in the list has no next one: it must not turn into "the second".
        assert!(next_display(&all, 44).is_none());
        assert!(next_display(&all, 0).is_none());
        // One display, or none, has nowhere to go.
        assert!(next_display(&all[..1], 11).is_none());
        assert!(next_display(&[], 11).is_none());
        // Two displays swap.
        assert_eq!(next_display(&all[..2], 22).map(|d| d.handle), Some(11));
    }

    #[test]
    fn halves_meet_in_the_middle() {
        let work = PxRect::new(0, 35, 1921, 1140);
        let left = half(work, true);
        let right = half(work, false);
        assert_eq!(left.right, right.left);
        assert_eq!((left.left, right.right), (0, 1921));
        assert_eq!((left.top, left.bottom), (35, 1140));
    }

    #[test]
    fn a_window_keeps_its_place_on_another_display() {
        let from = PxRect::new(0, 0, 1000, 1000);
        let to = PxRect::new(1000, 0, 3000, 2000);
        let moved = carried(PxRect::new(100, 200, 600, 700), from, to);
        assert_eq!(moved, PxRect::new(1200, 400, 2200, 1400));
        // A window hanging off its display is brought fully onto the new one.
        let moved = carried(PxRect::new(800, 800, 1300, 1300), from, to);
        assert!(moved.right <= to.right && moved.bottom <= to.bottom);
    }
}
