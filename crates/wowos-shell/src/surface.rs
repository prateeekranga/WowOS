//! Turning an ordinary window into a shell surface: frameless, absent from the taskbar and from
//! Alt+Tab, and above other windows.
//!
//! The window toolkit rewrites a window's styles whenever one of its own settings changes (showing
//! and hiding included), which would undo everything done here. So once a window is adopted, it is
//! shown, hidden, moved and stacked only through this module.
//!
//! Nothing in the program calls such a setter on a surface today, and the hook below (see
//! `frameless`) is only a second line of defence: it keeps the frame styles from coming back,
//! which is what would otherwise cost the window a title strip of its client area. It cannot make
//! a toolkit setter harmless. The toolkit also hides a window it believes is not visible (every
//! surface, as they are shown natively) before it rewrites the styles, and only the periodic
//! `look` would show it again.

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DWMWA_BORDER_COLOR, DWMWA_EXCLUDED_FROM_PEEK, DWMWA_TRANSITIONS_FORCEDISABLED, DWMWA_WINDOW_CORNER_PREFERENCE,
    DWMWCP_DONOTROUND, DWMWINDOWATTRIBUTE, DwmSetWindowAttribute,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, GetLastInputInfo, LASTINPUTINFO, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GWL_EXSTYLE, GWL_STYLE, GetCursorPos, GetForegroundWindow, GetSystemMetrics, GetWindowLongPtrW, GetWindowRect,
    HWND_NOTOPMOST, HWND_TOPMOST, IsWindowVisible, SM_SWAPBUTTON, STYLESTRUCT, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, SWP_FRAMECHANGED, SWP_NOACTIVATE,
    SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE, SWP_NOZORDER, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCPAINT, WM_STYLECHANGING, WS_CAPTION, WS_CLIPCHILDREN, WS_CLIPSIBLINGS,
    WS_EX_APPWINDOW, WS_EX_CLIENTEDGE, WS_EX_DLGMODALFRAME, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_STATICEDGE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_EX_WINDOWEDGE, WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_POPUP, WS_SYSMENU, WS_THICKFRAME,
    WS_VISIBLE,
};

use crate::PxRect;

/// `DWMWA_COLOR_NONE`: no border at all.
const COLOR_NONE: u32 = 0xFFFF_FFFE;

/// Our entry among a window's extra message handlers. Any number that is ours alone.
const FRAME_KEEPER: usize = 0x4F52_4C01;

/// Two messages Windows sends a window to have a themed title bar drawn. Not in the headers,
/// unchanged for many versions.
const WM_NCUAHDRAWCAPTION: u32 = 0x00AE;
const WM_NCUAHDRAWFRAME: u32 = 0x00AF;

/// The style bits that draw a frame: a title strip, a sizing border, the system menu and its
/// buttons. A surface has none of them.
const FRAME_STYLE: u32 = WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0;

/// The extended style bits that draw an edge, or that give the window a taskbar button. Windows
/// works the client area out from the edge bits even for a window with no caption.
const FRAME_EX_STYLE: u32 = WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0 | WS_EX_STATICEDGE.0 | WS_EX_DLGMODALFRAME.0 | WS_EX_APPWINDOW.0;

/// The style bits a hooked surface keeps whatever it is told: what `adopt` made, and what a
/// toolkit rewrite drops (it never sets a plain pop-up).
const KEPT_STYLE: u32 = WS_POPUP.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0;
const KEPT_EX_STYLE: u32 = WS_EX_TOOLWINDOW.0;

/// What the window style of a surface is, given the style a window has now: no frame, a plain
/// pop-up, and its children and siblings clipped. One definition, used by `adopt` and by the tests
/// that pin what the hook below may keep.
pub(crate) fn surface_style(style: u32) -> u32 {
    (style & !FRAME_STYLE) | KEPT_STYLE
}

/// The same for the extended style: no edges and no taskbar button, a tool window (so no Alt+Tab
/// entry), and above other windows. Whether it takes the keyboard (`WS_EX_NOACTIVATE`) is not
/// decided here.
pub(crate) fn surface_ex_style(ex: u32) -> u32 {
    (ex & !FRAME_EX_STYLE) | KEPT_EX_STYLE | WS_EX_TOPMOST.0
}

/// What a style change on a hooked surface comes to: the frame (or edge) bits of the proposed
/// style are removed and the bits that make it a surface are kept from the style it has now.
/// Everything else in the proposal passes: the stacking band (`WS_EX_TOPMOST`), whether the
/// window takes the keyboard (`WS_EX_NOACTIVATE`), click-through (`WS_EX_TRANSPARENT` and
/// `WS_EX_LAYERED`), and `WS_VISIBLE` belong to the code that sets them, and a bit forced here
/// would disagree with what that code did.
fn keep_surface_bits(old: u32, new: u32, extended: bool) -> u32 {
    if extended { (new & !FRAME_EX_STYLE) | (old & KEPT_EX_STYLE) } else { (new & !FRAME_STYLE) | (old & KEPT_STYLE) }
}

fn set_attribute<T>(window: HWND, attribute: DWMWINDOWATTRIBUTE, value: &T) {
    // SAFETY: `value` is a live reference and the size passed is its size.
    let _ = unsafe { DwmSetWindowAttribute(window, attribute, (value as *const T).cast::<c_void>(), size_of::<T>() as u32) };
}

/// Styles a window as a shell surface.
///
/// A surface that does not take focus (the menu bar, the dock) never becomes the active window, so
/// clicking it leaves the app the person was using in front.
pub fn adopt(window: HWND, takes_focus: bool) {
    // SAFETY: style calls on a window handle; a stale handle makes them fail harmlessly.
    unsafe {
        let style = surface_style(GetWindowLongPtrW(window, GWL_STYLE) as u32);
        SetWindowLongPtrW(window, GWL_STYLE, style as isize);

        let ex = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let mut ex = surface_ex_style(ex & !WS_EX_NOACTIVATE.0);
        if !takes_focus {
            ex |= WS_EX_NOACTIVATE.0;
        }
        SetWindowLongPtrW(window, GWL_EXSTYLE, ex as isize);

        let _ = SetWindowPos(
            window,
            Some(HWND_TOPMOST),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOOWNERZORDER,
        );
    }
    let yes: i32 = 1;
    // Stay put while the desktop is being peeked at, and appear without the system's own animation.
    set_attribute(window, DWMWA_EXCLUDED_FROM_PEEK, &yes);
    set_attribute(window, DWMWA_TRANSITIONS_FORCEDISABLED, &yes);
    set_attribute(window, DWMWA_BORDER_COLOR, &COLOR_NONE);
    set_attribute(window, DWMWA_WINDOW_CORNER_PREFERENCE, &DWMWCP_DONOTROUND.0);
}

/// Sees the frame messages of a surface before the toolkit does, and the changes to its styles
/// before they are applied.
unsafe extern "system" fn frameless(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM, _id: usize, _data: usize) -> LRESULT {
    // SAFETY: every call passes on what Windows handed this procedure, for the window it was
    // handed for.
    unsafe {
        match message {
            // Windows works the frame out from the styles as they are now, which is no frame.
            // The toolkit must not answer in its place: that is how the stale title bar arises.
            WM_NCCALCSIZE => DefWindowProcW(window, message, wparam, lparam),
            // The toolkit still hears that the window became active or stopped being so; the -1
            // tells Windows to repaint nothing on that account.
            WM_NCACTIVATE => DefSubclassProc(window, message, wparam, LPARAM(-1)),
            // A surface has no frame to paint.
            WM_NCPAINT | WM_NCUAHDRAWCAPTION | WM_NCUAHDRAWFRAME => LRESULT(0),
            // Whatever asks to change the window's styles, the frame does not come back: the
            // proposed styles are corrected before they are applied, and the toolkit and Windows
            // go on to see the corrected ones.
            WM_STYLECHANGING => {
                // SAFETY: for this message `lparam` is null or points at the `STYLESTRUCT` of the
                // change, which stays valid for the call; `wparam` says which style it is.
                if let Some(change) = (lparam.0 as *mut STYLESTRUCT).as_mut() {
                    match wparam.0 as i32 {
                        n if n == GWL_STYLE.0 => change.styleNew = keep_surface_bits(change.styleOld, change.styleNew, false),
                        n if n == GWL_EXSTYLE.0 => change.styleNew = keep_surface_bits(change.styleOld, change.styleNew, true),
                        _ => {}
                    }
                }
                DefSubclassProc(window, message, wparam, lparam)
            }
            WM_NCDESTROY => {
                let _ = RemoveWindowSubclass(window, Some(frameless), FRAME_KEEPER);
                DefSubclassProc(window, message, wparam, lparam)
            }
            _ => DefSubclassProc(window, message, wparam, lparam),
        }
    }
}

/// Stops Windows painting a title strip across the top of a surface. Returns false if that could
/// not be arranged.
///
/// The toolkit makes every window with a title bar and hides it by answering, itself, the
/// question of where the frame ends. Windows is never asked, so it goes on believing the title
/// bar is there. `adopt` then takes the title-bar style away, which also switches off the
/// modern drawing of frames for the window. Left like that, each time the window becomes the
/// active one, or stops being it, Windows paints an old-fashioned title strip with the window's
/// name straight over the top of it, and the strip stays.
///
/// The same hook also corrects any later change of the window's styles, from whoever makes it, so
/// that the frame styles do not come back and bring the title strip's share of the client area
/// with them (see `keep_surface_bits`).
///
/// Call it after `adopt`, on the thread the window belongs to: Windows refuses this kind of hook
/// from any other.
pub fn unframe(window: HWND) -> bool {
    // SAFETY: `frameless` has the signature Windows expects and exists for the whole program.
    unsafe {
        if !SetWindowSubclass(window, Some(frameless), FRAME_KEEPER, 0).as_bool() {
            return false;
        }
        // Have the frame worked out again, now that the question reaches Windows.
        let _ = SetWindowPos(
            window,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED | SWP_NOOWNERZORDER,
        );
    }
    true
}

/// Moves and sizes a surface, in physical pixels on the virtual screen, keeping it above other windows.
///
/// A window that lands on a display with another scale is told so by Windows, during the move, and the
/// toolkit then gives it the size that keeps its contents as large as they looked before. That is not the
/// size asked for here, so it is asked for once more: the window is on its display by then, and no scale
/// changes.
pub fn place(window: HWND, rect: PxRect) {
    put(window, rect, HWND_TOPMOST);
    if bounds(window) != rect {
        put(window, rect, HWND_TOPMOST);
    }
}

/// The same for a surface that another one, `front`, is to stand in front of: it goes right behind that one, and never comes before it on the
/// way, as it would with [`place`] and a [`raise`] of the other after it. When `front` is gone, it is placed as by [`place`].
pub fn place_behind(window: HWND, rect: PxRect, front: HWND) {
    if !put(window, rect, front) {
        return place(window, rect);
    }
    if bounds(window) != rect {
        put(window, rect, front);
    }
}

/// `before` is the window that comes right before this one, going from front to back. False when Windows refused.
fn put(window: HWND, rect: PxRect, before: HWND) -> bool {
    let flags = SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    // SAFETY: as above.
    unsafe { SetWindowPos(window, Some(before), rect.left, rect.top, rect.width(), rect.height(), flags) }.is_ok()
}

/// The top left corner that puts something as large as `size` in the middle of `area`; never above or left of it, so
/// that the title bar of a window that does not fit stays in reach.
fn centred(size: (i32, i32), area: PxRect) -> (i32, i32) {
    (area.left + ((area.width() - size.0) / 2).max(0), area.top + ((area.height() - size.1) / 2).max(0))
}

/// Puts an ordinary window of ours in the middle of `area`, without showing it. One that lands on a display with
/// another scale changes its size there, so that is looked at once more.
pub fn centre(window: HWND, area: PxRect) {
    for _ in 0..2 {
        let is = bounds(window);
        let (left, top) = centred((is.width(), is.height()), area);
        if (is.left, is.top) == (left, top) {
            return;
        }
        // SAFETY: as above.
        let _ = unsafe { SetWindowPos(window, None, left, top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOOWNERZORDER) };
    }
}

/// Where a surface is now.
pub fn bounds(window: HWND) -> PxRect {
    let mut rect = RECT::default();
    // SAFETY: `rect` is valid for the call.
    let _ = unsafe { GetWindowRect(window, &mut rect) };
    rect.into()
}

/// Puts a surface back on top of other always-on-top windows without moving it.
pub fn raise(window: HWND) {
    // SAFETY: as above.
    let _ = unsafe {
        SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER)
    };
}

/// Shows a surface. With `focus`, it also becomes the window that receives the keyboard.
pub fn show(window: HWND, focus: bool) {
    // SAFETY: as above.
    unsafe {
        if focus {
            let _ = ShowWindow(window, SW_SHOW);
            let _ = SetForegroundWindow(window);
        } else {
            let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        }
    }
    raise(window);
}

pub fn hide(window: HWND) {
    // SAFETY: as above.
    let _ = unsafe { ShowWindow(window, SW_HIDE) };
}

pub fn is_visible(window: HWND) -> bool {
    // SAFETY: as above.
    unsafe { IsWindowVisible(window).as_bool() }
}

pub fn is_foreground(window: HWND) -> bool {
    // SAFETY: plain query.
    unsafe { GetForegroundWindow() == window }
}

/// When the person last used the keyboard or the pointer, as Windows counts it (milliseconds, wrapping). Meant to be compared with an
/// earlier answer, to see whether anything has been used since. None when Windows does not say.
pub fn last_input() -> Option<u32> {
    let mut info = LASTINPUTINFO { cbSize: size_of::<LASTINPUTINFO>() as u32, dwTime: 0 };
    // SAFETY: `info` is valid for the call and says how large it is.
    unsafe { GetLastInputInfo(&mut info) }.as_bool().then_some(info.dwTime)
}

/// Shows an ordinary window above the others and leaves the keyboard where it is. It is made topmost and at once not topmost again, which leaves
/// it on top of the others that are not: shown without the keyboard it may otherwise lie behind the window in front.
pub fn show_quietly(window: HWND) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER;
    // SAFETY: as above.
    unsafe {
        let _ = ShowWindow(window, SW_SHOWNOACTIVATE);
        let _ = SetWindowPos(window, Some(HWND_TOPMOST), 0, 0, 0, 0, flags);
        let _ = SetWindowPos(window, Some(HWND_NOTOPMOST), 0, 0, 0, 0, flags);
    }
}

/// Makes the pointer pass through a surface to whatever is beneath it, or stops doing so.
///
/// Both style bits are needed: alone, the "transparent" bit only lets the pointer through to
/// windows of the same thread.
pub fn set_click_through(window: HWND, through: bool) {
    // SAFETY: as above.
    unsafe {
        let ex = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
        let bits = WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0;
        let next = if through { ex | bits } else { ex & !bits };
        if next != ex {
            SetWindowLongPtrW(window, GWL_EXSTYLE, next as isize);
        }
    }
}

pub fn is_click_through(window: HWND) -> bool {
    // SAFETY: as above.
    unsafe { GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TRANSPARENT.0 != 0 }
}

/// The pointer's position, in physical pixels on the virtual screen.
pub fn cursor() -> Option<(i32, i32)> {
    let mut point = POINT::default();
    // SAFETY: `point` is valid for the call.
    unsafe { GetCursorPos(&mut point) }.ok().map(|()| (point.x, point.y))
}

/// Whether the primary mouse button is down now, wherever the pointer is. "Primary" is the button
/// the person set up as such: with the buttons swapped it is the physical right one. Windows reports
/// the physical buttons, whatever they are mapped to, so the mapping is looked up with each call.
pub fn primary_button_down() -> bool {
    // SAFETY: plain queries.
    unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) != 0 { VK_RBUTTON } else { VK_LBUTTON };
        GetAsyncKeyState(i32::from(key.0)) < 0
    }
}

/// The styles of a window, for diagnostics: (style, extended style).
pub fn styles(window: HWND) -> (u32, u32) {
    // SAFETY: as above.
    unsafe { (GetWindowLongPtrW(window, GWL_STYLE) as u32, GetWindowLongPtrW(window, GWL_EXSTYLE) as u32) }
}

/// True if the styles are still those of a surface. The toolkit can undo them; see the module notes.
pub fn is_adopted(window: HWND) -> bool {
    let (style, ex) = styles(window);
    style & WS_CAPTION.0 != WS_CAPTION.0 && ex & WS_EX_TOOLWINDOW.0 != 0 && ex & WS_EX_APPWINDOW.0 == 0
}

#[allow(dead_code)]
const _: u32 = WS_VISIBLE.0;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::control::nearest_first;
    use crate::util::hwnd_id;
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::WindowsAndMessaging::{
        CreateWindowExW, DestroyWindow, WS_EX_ACCEPTFILES, WS_MAXIMIZE, WS_OVERLAPPEDWINDOW,
    };
    use windows::core::w;

    /// The bits the hook must leave to whoever owns them.
    const OTHERS_EX: u32 = WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0;

    fn has(style: u32, bits: u32) -> bool {
        style & bits == bits
    }

    #[test]
    fn a_window_goes_to_the_middle_of_a_display_with_its_title_bar_in_reach() {
        assert_eq!(centred((800, 600), PxRect::new(0, 0, 1920, 1140)), (560, 270));
        // On a display to the left and higher up, whose corner is not the origin.
        assert_eq!(centred((800, 600), PxRect::new(-1280, -300, 0, 700)), (-1040, -100));
        // Too large: it begins where the display does, and goes over the far edges.
        assert_eq!(centred((3000, 2000), PxRect::new(1920, 40, 3840, 1080)), (1920, 40));
    }

    #[test]
    fn a_surface_style_has_no_frame_and_is_a_clipped_popup() {
        let given = WS_CAPTION.0 | WS_THICKFRAME.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0 | WS_MAXIMIZEBOX.0 | WS_CLIPSIBLINGS.0 | WS_VISIBLE.0;
        let style = surface_style(given);
        assert_eq!(style & FRAME_STYLE, 0);
        assert!(has(style, WS_POPUP.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0));
        assert!(has(style, WS_VISIBLE.0), "bits that are not the frame's are not touched");
        assert_eq!(surface_style(style), style, "doing it twice changes nothing");
        // Not a number of bits cleared by accident: a style with none of the frame comes back with only the three added.
        assert_eq!(surface_style(WS_VISIBLE.0), WS_VISIBLE.0 | WS_POPUP.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0);
    }

    #[test]
    fn a_surface_ex_style_is_a_topmost_tool_window_without_edges() {
        let given = WS_EX_WINDOWEDGE.0 | WS_EX_CLIENTEDGE.0 | WS_EX_STATICEDGE.0 | WS_EX_DLGMODALFRAME.0 | WS_EX_APPWINDOW.0 | WS_EX_ACCEPTFILES.0;
        let ex = surface_ex_style(given);
        assert_eq!(ex & FRAME_EX_STYLE, 0);
        assert!(has(ex, WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0));
        assert!(has(ex, WS_EX_ACCEPTFILES.0), "bits that are not ours to decide are not touched");
        assert_eq!(surface_ex_style(ex), ex, "doing it twice changes nothing");
        // Whether the window takes the keyboard is decided by the caller, neither added nor taken away here.
        assert!(!has(surface_ex_style(0), WS_EX_NOACTIVATE.0));
        assert!(has(surface_ex_style(WS_EX_NOACTIVATE.0), WS_EX_NOACTIVATE.0));
    }

    #[test]
    fn the_hook_takes_the_frame_out_of_what_the_toolkit_writes_and_keeps_what_adopt_made() {
        // What `adopt` left, and what the toolkit would write over it: a title bar, a system menu, windowed edge, no pop-up.
        let old = surface_style(0);
        let toolkit = WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPSIBLINGS.0 | WS_VISIBLE.0;
        let style = keep_surface_bits(old, toolkit, false);
        assert_eq!(style & FRAME_STYLE, 0);
        assert!(has(style, WS_POPUP.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0 | WS_VISIBLE.0));

        let old_ex = surface_ex_style(WS_EX_NOACTIVATE.0);
        let toolkit_ex = WS_EX_WINDOWEDGE.0 | WS_EX_ACCEPTFILES.0;
        let ex = keep_surface_bits(old_ex, toolkit_ex, true);
        assert_eq!(ex & FRAME_EX_STYLE, 0);
        assert!(has(ex, WS_EX_TOOLWINDOW.0), "the tool window bit is kept, or the window gets back into Alt+Tab");
        assert!(has(ex, WS_EX_ACCEPTFILES.0));
    }

    #[test]
    fn the_hook_never_decides_stacking_focus_or_click_through() {
        let old = surface_ex_style(OTHERS_EX);
        // Whatever the old styles had, the proposal decides these four, bit by bit.
        for new in 0..16u32 {
            let bits = [WS_EX_TOPMOST.0, WS_EX_NOACTIVATE.0, WS_EX_TRANSPARENT.0, WS_EX_LAYERED.0]
                .iter()
                .enumerate()
                .fold(0, |bits, (i, bit)| if new & (1 << i) != 0 { bits | bit } else { bits });
            let result = keep_surface_bits(old, bits | WS_EX_WINDOWEDGE.0, true);
            assert_eq!(result & OTHERS_EX, bits, "proposal {new:#06b}");
        }
        // Turning click-through on or off, as `set_click_through` does, comes through unchanged.
        let through = old | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0;
        assert_eq!(keep_surface_bits(old, through, true), through);
        assert_eq!(keep_surface_bits(through, old, true), old);
    }

    #[test]
    fn the_hook_changes_nothing_that_is_already_a_surface_and_nothing_outside_the_frame_bits() {
        // A small deterministic spread of style words.
        let mut state = 0x1234_5678_u32;
        let mut next = || {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            state
        };
        for _ in 0..2000 {
            let (old, new) = (next(), next());
            for extended in [false, true] {
                let (frame, kept) = if extended { (FRAME_EX_STYLE, KEPT_EX_STYLE) } else { (FRAME_STYLE, KEPT_STYLE) };
                let result = keep_surface_bits(old, new, extended);
                assert_eq!(result & frame & !kept, 0, "no frame bit unless it is one that is kept");
                assert_eq!(result & !(frame | kept), new & !(frame | kept), "bits that are neither frame nor kept are the proposal's");
                assert_eq!(keep_surface_bits(old, result, extended), result, "idempotent");
            }
        }
        let style = surface_style(WS_VISIBLE.0 | WS_MAXIMIZE.0);
        assert_eq!(keep_surface_bits(style, style, false), style);
        let ex = surface_ex_style(WS_EX_NOACTIVATE.0 | WS_EX_LAYERED.0);
        assert_eq!(keep_surface_bits(ex, ex, true), ex);
    }

    /// A real window on this thread, hidden and never shown, taken through `adopt` and `unframe`
    /// and then written over the way the toolkit writes a window's styles. This is the hook running
    /// as Windows calls it; the pure tests above cannot show that Windows honours what it returns.
    #[test]
    fn a_hooked_window_keeps_its_surface_styles_when_something_rewrites_them() {
        // SAFETY: plain calls on a window made here and destroyed here, on one thread.
        unsafe {
            let Ok(instance) = GetModuleHandleW(None) else { return };
            let created = CreateWindowExW(
                WS_EX_WINDOWEDGE | WS_EX_ACCEPTFILES,
                w!("STATIC"),
                w!(""),
                WS_OVERLAPPEDWINDOW | WS_CLIPSIBLINGS,
                0,
                0,
                100,
                100,
                None,
                None,
                Some(instance.into()),
                None,
            );
            // No window station to make one on (a service, say): nothing to test here.
            let Ok(window) = created else { return };

            adopt(window, false);
            assert!(unframe(window));
            assert!(is_adopted(window));
            let (adopted_style, adopted_ex) = styles(window);
            assert_eq!(adopted_style & FRAME_STYLE, 0);
            assert!(has(adopted_ex, WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0));

            // What the toolkit writes: a title bar, a menu, windowed edge, no pop-up, no tool window.
            SetWindowLongPtrW(window, GWL_STYLE, (WS_CAPTION.0 | WS_SYSMENU.0 | WS_CLIPSIBLINGS.0 | WS_MINIMIZEBOX.0) as isize);
            SetWindowLongPtrW(window, GWL_EXSTYLE, (WS_EX_WINDOWEDGE.0 | WS_EX_ACCEPTFILES.0 | WS_EX_APPWINDOW.0) as isize);
            let (style, ex) = styles(window);
            assert_eq!(style & FRAME_STYLE, 0, "no title bar came back");
            assert!(has(style, WS_POPUP.0 | WS_CLIPCHILDREN.0 | WS_CLIPSIBLINGS.0));
            assert_eq!(ex & FRAME_EX_STYLE, 0, "no edge and no taskbar button came back");
            assert!(has(ex, WS_EX_TOOLWINDOW.0), "still a tool window, so still out of Alt+Tab");
            assert!(has(ex, WS_EX_ACCEPTFILES.0), "what is not ours was written");
            // Focus follows the writer, not the hook. (The stacking bit is not tested: Windows keeps
            // `WS_EX_TOPMOST` in step with the window's place in the stack and ignores a style write to it.)
            assert_eq!(ex & WS_EX_NOACTIVATE.0, 0, "the hook does not force the no-activate bit back");

            // The ordinary use: a surface made click-through and back, as the pointer thread does.
            adopt(window, false);
            set_click_through(window, true);
            assert!(is_click_through(window));
            let (_, ex) = styles(window);
            assert!(has(ex, WS_EX_TOOLWINDOW.0 | WS_EX_TOPMOST.0 | WS_EX_NOACTIVATE.0 | WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0));
            set_click_through(window, false);
            assert!(!is_click_through(window));
            assert!(is_adopted(window));

            let _ = DestroyWindow(window);
        }
    }

    /// Two real windows on this thread, hidden and never shown: a menu bar, and a panel that hangs under it.
    #[test]
    fn a_surface_goes_right_behind_the_one_that_is_to_stand_in_front_of_it() {
        // SAFETY: plain calls on windows made here and destroyed here, on one thread.
        unsafe {
            let Ok(instance) = GetModuleHandleW(None) else { return };
            let new = || CreateWindowExW(WS_EX_TOOLWINDOW, w!("STATIC"), w!(""), WS_POPUP, 0, 0, 100, 100, None, None, Some(instance.into()), None);
            let (Ok(bar), Ok(panel)) = (new(), new()) else { return };
            adopt(bar, false);
            adopt(panel, true);
            let [bar_id, panel_id] = [bar, panel].map(hwnd_id);
            let order = || nearest_first(&[bar_id, panel_id]);
            let (first, second) = (PxRect::new(10, 5, 310, 405), PxRect::new(20, 5, 420, 505));

            place(panel, first);
            assert_eq!((order(), bounds(panel)), (vec![panel_id, bar_id], first), "a surface is placed in front of all");
            place_behind(panel, second, bar);
            assert_eq!((order(), bounds(panel)), (vec![bar_id, panel_id], second), "and this one behind the bar");
            assert!(has(styles(panel).1, WS_EX_TOPMOST.0), "still in front of ordinary windows");
            // What showing it and giving it the keyboard ends with, and what is done after that.
            raise(panel);
            raise(bar);
            assert_eq!(order(), [bar_id, panel_id]);

            // The display with that bar was unplugged: the panel gets its place all the same.
            let _ = DestroyWindow(bar);
            place_behind(panel, first, bar);
            assert_eq!(bounds(panel), first);
            let _ = DestroyWindow(panel);
        }
    }
}
