//! Keeping a strip of a display free of other apps' windows, the way the taskbar does.
//!
//! Windows calls a window that does this an "application desktop toolbar". The strip belongs to
//! a window of ours, but that window need not be the surface that is drawn there: a hidden one
//! holds the reservation, so surfaces can grow, shrink and overlap without the desktop being
//! rearranged every time.
//!
//! Every call here waits on Explorer. Make them all from one thread.

use std::mem::size_of;

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    ABE_BOTTOM, ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{RegisterWindowMessageW, SWP_NOACTIVATE, SWP_NOZORDER, SetWindowPos};
use windows::core::w;

use crate::geometry::PxRect;
use crate::model::DockPosition;

/// Explorer tells a reserving window that something changed with this code in `wparam`:
/// another bar moved, so the strip should be asked for again.
pub const POSITION_CHANGED: usize = 1;
/// And with this one when an app starts or stops using the whole display; `lparam` is non-zero
/// when it starts.
pub const FULL_SCREEN_APP: usize = 2;

/// The message Explorer sends to reserving windows. The same number for the whole session.
pub fn callback_message() -> u32 {
    // SAFETY: the name is a literal.
    unsafe { RegisterWindowMessageW(w!("WowOS.AppBar")) }
}

/// Which edge of the display a strip runs along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Top,
    Bottom,
    Left,
    Right,
}

impl Side {
    /// A strip on this side stands upright.
    pub fn is_upright(self) -> bool {
        matches!(self, Side::Left | Side::Right)
    }
}

impl From<DockPosition> for Side {
    fn from(position: DockPosition) -> Side {
        match position {
            DockPosition::Bottom => Side::Bottom,
            DockPosition::Left => Side::Left,
            DockPosition::Right => Side::Right,
        }
    }
}

/// The strip of `thickness` pixels along one side of `area`.
pub fn strip(area: PxRect, side: Side, thickness: i32) -> PxRect {
    match side {
        Side::Top => PxRect { bottom: area.top + thickness, ..area },
        Side::Bottom => PxRect { top: area.bottom - thickness, ..area },
        Side::Left => PxRect { right: area.left + thickness, ..area },
        Side::Right => PxRect { left: area.right - thickness, ..area },
    }
}

/// Explorer may move a proposed strip inwards to clear another bar on the same side. It does so
/// by trimming the rectangle, which also makes it thinner; this gives it back its thickness
/// from the edge Explorer settled on. (It also trims the ends of an upright one, to clear the bars along the top and
/// the bottom, and those stay as it says.)
pub fn keep_thickness(granted: PxRect, side: Side, thickness: i32) -> PxRect {
    strip(granted, side, thickness)
}

/// How far a taskbar may reach over a strip and still count as out of the way, in pixels: one that hides itself leaves a
/// line of two or three on the display.
const TASKBAR_LINE: i32 = 4;

/// Moves a strip inwards until it is clear of every taskbar that runs along its side.
///
/// Explorer does this itself for the taskbar of the main display. That it does so for those of the other displays is
/// written nowhere, so it is made sure of. Where Explorer has done it, this changes nothing.
pub fn clear_of(strip: PxRect, side: Side, taskbars: &[PxRect]) -> PxRect {
    taskbars.iter().filter(|bar| (bar.width() < bar.height()) == side.is_upright()).fold(strip, |strip, bar| {
        let shared = if side.is_upright() {
            strip.right.min(bar.right) - strip.left.max(bar.left)
        } else {
            strip.bottom.min(bar.bottom) - strip.top.max(bar.top)
        };
        if !strip.intersects(bar) || shared <= TASKBAR_LINE {
            return strip;
        }
        match side {
            Side::Top => strip.offset(0, bar.bottom - strip.top),
            Side::Bottom => strip.offset(0, bar.top - strip.bottom),
            Side::Left => strip.offset(bar.right - strip.left, 0),
            Side::Right => strip.offset(bar.left - strip.right, 0),
        }
    })
}

/// One reserved strip, held by one window.
pub struct Reservation {
    window: HWND,
    side: Side,
    /// What we last asked for, and what Explorer gave.
    held: Option<(PxRect, PxRect)>,
    /// Another bar moved since; Explorer should be asked again.
    stale: bool,
}

impl Reservation {
    /// Registers `window` with Explorer. Nothing is reserved until [`Reservation::reserve`].
    pub fn register(window: HWND, side: Side) -> Option<Reservation> {
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: window,
            uCallbackMessage: callback_message(),
            ..Default::default()
        };
        // SAFETY: `data` is a properly sized APPBARDATA.
        let registered = unsafe { SHAppBarMessage(ABM_NEW, &mut data) } != 0;
        registered.then_some(Reservation { window, side, held: None, stale: false })
    }

    pub fn side(&self) -> Side {
        self.side
    }

    /// The strip Explorer last agreed to.
    pub fn granted(&self) -> Option<PxRect> {
        self.held.map(|(_, granted)| granted)
    }

    /// Asks for `thickness` pixels along our side of `display`. Does nothing when that is what
    /// we already hold, so it can be called freely. Returns the strip Explorer agreed to.
    ///
    /// `taskbars` is asked for the taskbars that are in sight (see `clear_of`), and only when Explorer is asked at all.
    ///
    /// `offered` is told the strip that Explorer offers, just before it is set. Setting it changes
    /// the usable area of the display for everyone who reads it, so anyone who has to tell our own
    /// strip from the rest must know it by then.
    pub fn reserve(
        &mut self,
        display: PxRect,
        thickness: i32,
        taskbars: impl FnOnce() -> Vec<PxRect>,
        offered: impl FnOnce(PxRect),
    ) -> PxRect {
        let wanted = strip(display, self.side, thickness);
        if let Some((asked, granted)) = self.held
            && asked == wanted
            && !self.stale
        {
            return granted;
        }
        self.stale = false;
        let mut data = APPBARDATA {
            cbSize: size_of::<APPBARDATA>() as u32,
            hWnd: self.window,
            uEdge: match self.side {
                Side::Top => ABE_TOP,
                Side::Bottom => ABE_BOTTOM,
                Side::Left => ABE_LEFT,
                Side::Right => ABE_RIGHT,
            },
            rc: wanted.into(),
            ..Default::default()
        };
        // SAFETY: `data` is a properly sized APPBARDATA for both calls; the window is ours.
        let granted = unsafe {
            SHAppBarMessage(ABM_QUERYPOS, &mut data);
            let granted = clear_of(keep_thickness(data.rc.into(), self.side, thickness), self.side, &taskbars());
            // Setting a strip makes Explorer tell every other bar, ours included. Setting one
            // that has not changed would have two bars of ours answering each other for ever.
            if self.held == Some((wanted, granted)) {
                return granted;
            }
            offered(granted);
            data.rc = granted.into();
            SHAppBarMessage(ABM_SETPOS, &mut data);
            let granted: PxRect = data.rc.into();
            let _ = SetWindowPos(
                self.window,
                None,
                granted.left,
                granted.top,
                granted.width(),
                granted.height(),
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            granted
        };
        self.held = Some((wanted, granted));
        granted
    }

    /// Makes the next [`Reservation::reserve`] ask Explorer again even if we want nothing new.
    /// For when Explorer says another bar moved.
    pub fn invalidate(&mut self) {
        self.stale = true;
    }

    /// Hands the strip back. Call before destroying the window.
    pub fn release(self) {
        let mut data = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: self.window, ..Default::default() };
        // SAFETY: `data` is a properly sized APPBARDATA.
        unsafe { SHAppBarMessage(ABM_REMOVE, &mut data) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DISPLAY: PxRect = PxRect::new(0, 0, 1920, 1200);

    #[test]
    fn strips_run_along_their_edge() {
        assert_eq!(strip(DISPLAY, Side::Top, 35), PxRect::new(0, 0, 1920, 35));
        assert_eq!(strip(DISPLAY, Side::Bottom, 90), PxRect::new(0, 1110, 1920, 1200));
        assert_eq!(strip(DISPLAY, Side::Left, 90), PxRect::new(0, 0, 90, 1200));
        assert_eq!(strip(DISPLAY, Side::Right, 90), PxRect::new(1830, 0, 1920, 1200));
        let second = PxRect::new(1920, -200, 4480, 1240);
        assert_eq!(strip(second, Side::Top, 28), PxRect::new(1920, -200, 4480, -172));
        assert_eq!(strip(second, Side::Left, 90), PxRect::new(1920, -200, 2010, 1240));
    }

    #[test]
    fn a_strip_pushed_inwards_keeps_its_thickness() {
        // Another bar holds the top 40 pixels: Explorer trims our 35 down to nothing below it.
        let trimmed = PxRect::new(0, 40, 1920, 40);
        assert_eq!(keep_thickness(trimmed, Side::Top, 35), PxRect::new(0, 40, 1920, 75));
        // And the same from the bottom.
        let trimmed = PxRect::new(0, 1150, 1920, 1150);
        assert_eq!(keep_thickness(trimmed, Side::Bottom, 90), PxRect::new(0, 1060, 1920, 1150));
        // An upright one beside another program's bar of 60, with the menu bar above it and the taskbar below.
        let trimmed = PxRect::new(60, 35, 90, 1140);
        assert_eq!(keep_thickness(trimmed, Side::Left, 90), PxRect::new(60, 35, 150, 1140));
        assert_eq!(keep_thickness(PxRect::new(1830, 35, 1860, 1140), Side::Right, 90), PxRect::new(1770, 35, 1860, 1140));
        // Untouched strips stay as they are.
        assert_eq!(keep_thickness(strip(DISPLAY, Side::Bottom, 90), Side::Bottom, 90), strip(DISPLAY, Side::Bottom, 90));
    }

    #[test]
    fn a_strip_moves_inwards_until_it_is_clear_of_a_taskbar_on_its_side() {
        let (main, second) = (PxRect::new(0, 1140, 1920, 1200), PxRect::new(1920, 1392, 4480, 1440));
        let display = PxRect::new(1920, 0, 4480, 1440);
        let bottom = strip(display, Side::Bottom, 90);
        assert_eq!(clear_of(bottom, Side::Bottom, &[main, second]), PxRect::new(1920, 1302, 4480, 1392));
        // Explorer has put it there already, or there is no taskbar on that display.
        assert_eq!(clear_of(PxRect::new(1920, 1302, 4480, 1392), Side::Bottom, &[main, second]), PxRect::new(1920, 1302, 4480, 1392));
        assert_eq!(clear_of(bottom, Side::Bottom, &[main]), bottom);
        // A taskbar along the top, and one that stands at the side: a strip only gets out of the way of the first.
        assert_eq!(clear_of(strip(DISPLAY, Side::Top, 35), Side::Top, &[PxRect::new(0, 0, 1920, 60)]), PxRect::new(0, 60, 1920, 95));
        let upright = PxRect::new(0, 0, 60, 1200);
        assert_eq!(clear_of(strip(DISPLAY, Side::Top, 35), Side::Top, &[upright]), strip(DISPLAY, Side::Top, 35));
        // An upright strip gets out of the way of an upright taskbar, and not of one that it only ends at.
        assert_eq!(clear_of(strip(DISPLAY, Side::Left, 90), Side::Left, &[upright]), PxRect::new(60, 0, 150, 1200));
        let right = PxRect::new(1860, 0, 1920, 1200);
        assert_eq!(clear_of(strip(DISPLAY, Side::Right, 90), Side::Right, &[right]), PxRect::new(1770, 0, 1860, 1200));
        assert_eq!(clear_of(strip(DISPLAY, Side::Left, 90), Side::Left, &[main]), strip(DISPLAY, Side::Left, 90));
    }

    #[test]
    fn a_taskbar_that_hides_itself_is_not_in_the_way() {
        let bottom = strip(DISPLAY, Side::Bottom, 90);
        // Most of it lies below the display.
        assert_eq!(clear_of(bottom, Side::Bottom, &[PxRect::new(0, 1198, 1920, 1258)]), bottom);
        assert_eq!(clear_of(strip(DISPLAY, Side::Top, 35), Side::Top, &[PxRect::new(0, -58, 1920, 2)]), strip(DISPLAY, Side::Top, 35));
    }
}
