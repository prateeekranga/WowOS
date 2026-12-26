//! Live pictures of other programs' windows, drawn by Windows.
//!
//! Windows puts the screen together from a picture of every window, and draws one a second time, at any size, into a
//! window of ours when asked. The taskbar's own previews are made this way. Such a picture stays up to date by itself
//! and costs this program next to nothing. It also never comes into its hands: the program says where to draw, and
//! cannot read what is drawn.
//!
//! A minimised window is shown as it was last seen. A picture lies over everything else in our window, the page of a
//! web view included. Its own corners are as round as the window's, and what is behind it shows there. Of several pictures
//! over each other, the one that was asked for last is in front, wherever they are moved.

use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{
    DWM_THUMBNAIL_PROPERTIES, DWM_TNP_OPACITY, DWM_TNP_RECTDESTINATION, DWM_TNP_RECTSOURCE, DWM_TNP_VISIBLE, DwmFlush,
    DwmQueryThumbnailSourceSize, DwmRegisterThumbnail, DwmUnregisterThumbnail, DwmUpdateThumbnailProperties,
};
use windows::Win32::UI::WindowsAndMessaging::{FindWindowExW, GetShellWindow, IsWindowVisible};
use windows::core::w;

use crate::geometry::PxRect;
use crate::surface;

/// The picture of one window in one window of ours. It is gone when this is dropped.
#[derive(Debug)]
pub struct Thumbnail {
    id: isize,
}

impl Thumbnail {
    /// Asks for a picture of `window` in `ours`, a top-level window of this program. Nothing is seen of it until it is
    /// given a place. `None` when Windows has no picture to give: the window has gone, or is not a top-level one.
    pub fn of(window: HWND, ours: HWND) -> Option<Thumbnail> {
        // SAFETY: plain call; a stale or null handle makes it fail.
        unsafe { DwmRegisterThumbnail(ours, window) }.ok().map(|id| Thumbnail { id })
    }

    /// The same for the desktop, the wallpaper and what lies on it, with the place it has on the virtual screen: it goes over
    /// all displays. `None` when the icons are in another window than Explorer has for the desktop. Programs that move the
    /// wallpaper arrange it so, and the picture would then be of only a part of what is seen.
    pub fn of_desktop(ours: HWND) -> Option<(Thumbnail, PxRect)> {
        // SAFETY: plain queries.
        let desktop = unsafe {
            let desktop = GetShellWindow();
            let whole = IsWindowVisible(desktop).as_bool() && FindWindowExW(Some(desktop), None, w!("SHELLDLL_DefView"), None).is_ok();
            whole.then_some(desktop)
        }?;
        Thumbnail::of(desktop, ours).map(|picture| (picture, surface::bounds(desktop)))
    }

    /// The window's size as Windows draws it, in physical pixels, without the invisible border that ordinary windows
    /// have. That of a minimised window is the size it had, and one that was never on the screen gets a size of
    /// Windows' choosing. `None` when there is nothing to draw.
    pub fn size(&self) -> Option<(i32, i32)> {
        // SAFETY: plain query with a handle that is ours until this is dropped.
        let size = unsafe { DwmQueryThumbnailSourceSize(self.id) }.ok()?;
        (size.cx > 0 && size.cy > 0).then_some((size.cx, size.cy))
    }

    /// Draws it at `place`, in physical pixels from the corner of our window, where 255 is fully `opaque`. A place of
    /// another shape than the window is not filled: the picture keeps the window's shape.
    pub fn show(&self, place: PxRect, opaque: u8) -> bool {
        self.draw(place, None, opaque)
    }

    /// Draws only a `part` of the window there, in physical pixels from the corner of that window.
    pub fn show_part(&self, part: PxRect, place: PxRect, opaque: u8) -> bool {
        self.draw(place, Some(part), opaque)
    }

    fn draw(&self, place: PxRect, part: Option<PxRect>, opaque: u8) -> bool {
        let source = if part.is_some() { DWM_TNP_RECTSOURCE } else { 0 };
        let wanted = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_OPACITY | DWM_TNP_VISIBLE | source,
            rcDestination: place.into(),
            rcSource: part.unwrap_or_default().into(),
            opacity: opaque,
            fVisible: true.into(),
            ..Default::default()
        };
        // SAFETY: plain call with a handle that is ours until this is dropped; `wanted` outlives it.
        unsafe { DwmUpdateThumbnailProperties(self.id, &wanted) }.is_ok()
    }
}

impl Drop for Thumbnail {
    fn drop(&mut self) {
        // SAFETY: the handle is ours, and is not used after this.
        let _ = unsafe { DwmUnregisterThumbnail(self.id) };
    }
}

/// Waits until Windows has drawn the screen once more. For a thread that moves a picture one step at a time.
pub fn next_frame() {
    let began = Instant::now();
    // SAFETY: plain call.
    let drawn = unsafe { DwmFlush() };
    // With the screen off there may be nothing to wait for.
    if drawn.is_err() || began.elapsed() < Duration::from_millis(1) {
        thread::sleep(Duration::from_millis(8));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WINDOW_EX_STYLE, WS_OVERLAPPEDWINDOW, WS_POPUP, WINDOW_STYLE};

    /// A window of the test's own, which is never shown.
    fn window(style: WINDOW_STYLE) -> HWND {
        // SAFETY: a plain window of a class that Windows has; destroyed at the end of the test.
        unsafe { CreateWindowExW(WINDOW_EX_STYLE(0), w!("STATIC"), w!("WowOS test"), style, 40, 40, 400, 300, None, None, None, None) }.unwrap()
    }

    #[test]
    fn there_is_no_picture_of_a_window_that_is_not_there() {
        let nothing = HWND::default();
        assert!(Thumbnail::of(nothing, nothing).is_none());
        let ours = window(WS_POPUP);
        assert!(Thumbnail::of(nothing, ours).is_none());
        // SAFETY: the test's own window.
        let _ = unsafe { DestroyWindow(ours) };
    }

    /// Needs Windows' window manager, which a computer without a screen may not run.
    #[test]
    #[ignore = "needs a desktop"]
    fn a_window_has_a_picture_that_can_be_given_a_place() {
        let (ours, other) = (window(WS_POPUP), window(WS_OVERLAPPEDWINDOW));
        let picture = Thumbnail::of(other, ours).expect("a picture of the test's own window");
        assert!(picture.size().is_some_and(|(width, height)| width > 0 && height > 0));
        assert!(picture.show(PxRect::from_size(10, 10, 200, 150), 255) && picture.show(PxRect::from_size(20, 10, 100, 75), 120));
        assert!(picture.show_part(PxRect::from_size(0, 0, 40, 30), PxRect::from_size(10, 10, 200, 150), 255));
        drop(picture);
        // SAFETY: the test's own windows.
        let _ = unsafe { (DestroyWindow(ours), DestroyWindow(other)) };
    }
}
