//! The displays attached to the machine.

use std::mem::size_of;

use windows::Win32::Foundation::{LPARAM, RECT};
use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW};
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::WindowsAndMessaging::MONITORINFOF_PRIMARY;
use windows::core::BOOL;

use crate::appearance;
use crate::geometry::PxRect;
use crate::model::{DisplayInfo, Rect};
use crate::util::from_wide;

#[derive(Clone, Debug, PartialEq)]
pub struct Display {
    /// The device name Windows gives the display, for example `\\.\DISPLAY1`.
    pub id: String,
    pub primary: bool,
    /// Device pixels per CSS pixel: the display's own scale (1.0 at 96 dpi, 1.25 at 120 dpi) times `text`.
    /// Everything of ours is drawn and measured with it, windows and pages alike.
    pub scale: f64,
    /// How much larger than usual the person has Windows show text, 1.0 to 2.25: the same on every display.
    pub text: f64,
    pub bounds: PxRect,
    /// The part of the display not reserved by the taskbar or other bars.
    pub work: PxRect,
    /// Valid until the display configuration changes. 0 for a pretend display.
    pub handle: isize,
}

impl Display {
    pub fn info(&self) -> DisplayInfo {
        let rect = |r: PxRect| Rect { x: r.left as f64, y: r.top as f64, width: r.width() as f64, height: r.height() as f64 };
        DisplayInfo { id: self.id.clone(), primary: self.primary, scale: self.scale, bounds: rect(self.bounds), work: rect(self.work) }
    }

    /// Converts a length in CSS pixels to physical pixels on this display.
    pub fn px(&self, css: f64) -> i32 {
        (css * self.scale).round() as i32
    }

    /// Whether this display exists only in the file that `WOWOS_DISPLAYS_FILE` names. Windows knows nothing
    /// of it, so no room can be kept on it.
    pub fn is_pretend(&self) -> bool {
        self.handle == 0
    }
}

fn describe(monitor: HMONITOR) -> Option<Display> {
    let mut info = MONITORINFOEXW::default();
    info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    // SAFETY: `info` is a properly sized MONITORINFOEXW, which starts with a MONITORINFO.
    let ok = unsafe { GetMonitorInfoW(monitor, &mut info as *mut MONITORINFOEXW as *mut MONITORINFO) };
    if !ok.as_bool() {
        return None;
    }
    let (mut dpi_x, mut dpi_y) = (96u32, 96u32);
    // SAFETY: both out pointers are valid for the call.
    let _ = unsafe { GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi_x, &mut dpi_y) };
    let text = appearance::text_scale();
    Some(Display {
        id: from_wide(&info.szDevice),
        primary: info.monitorInfo.dwFlags & MONITORINFOF_PRIMARY != 0,
        scale: dpi_x as f64 / 96.0 * text,
        text,
        bounds: info.monitorInfo.rcMonitor.into(),
        work: info.monitorInfo.rcWork.into(),
        handle: monitor.0 as isize,
    })
}

unsafe extern "system" fn collect(monitor: HMONITOR, _dc: HDC, _clip: *mut RECT, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the pointer to the Vec passed by `all`, alive for the whole enumeration.
    let list = unsafe { &mut *(data.0 as *mut Vec<Display>) };
    if let Some(d) = describe(monitor) {
        list.push(d);
    }
    true.into()
}

/// Every display: the main one first, the others from left to right and then from top to bottom. The one
/// source for all of the program, so that everything in it goes by the same displays. Empty only while
/// Windows is changing them.
pub fn all() -> Vec<Display> {
    if let Some(pretended) = pretended() {
        return pretended;
    }
    let mut list: Vec<Display> = Vec::new();
    // SAFETY: the callback only runs during this call and `list` outlives it.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(collect), LPARAM(&mut list as *mut _ as isize)) };
    list.sort_by_key(|d| (!d.primary, d.bounds.left, d.bounds.top));
    list
}

/// The main display: the one that has the taskbar's clock, and the origin of the virtual screen.
pub fn primary() -> Option<Display> {
    all().into_iter().next()
}

// Which of them ------------------------------------------------------------------------------------

/// Which of some displays a rectangle is on: the one that holds most of it. `None` when it touches none,
/// as a minimised window does, which Windows parks far away from all of them.
pub fn holding(displays: &[PxRect], rect: PxRect) -> Option<usize> {
    let mut best: Option<(usize, i64)> = None;
    for (index, display) in displays.iter().enumerate() {
        let shared = display.shared_area(&rect);
        // The first of two that hold as much of it: the main display, or the one further left.
        if shared > 0 && best.is_none_or(|(_, most)| shared > most) {
            best = Some((index, shared));
        }
    }
    best.map(|(index, _)| index)
}

/// Which of some displays a point is on.
pub fn at(displays: &[PxRect], x: i32, y: i32) -> Option<usize> {
    displays.iter().position(|display| display.contains(x, y))
}

/// The rectangle around all of some displays: what Windows calls the virtual screen.
pub fn around(displays: &[PxRect]) -> PxRect {
    let mut all = displays.iter();
    let Some(first) = all.next() else { return PxRect::default() };
    all.fold(*first, |sum, d| PxRect::new(sum.left.min(d.left), sum.top.min(d.top), sum.right.max(d.right), sum.bottom.max(d.bottom)))
}

// Pretend displays ---------------------------------------------------------------------------------

/// The displays a file describes, when `WOWOS_DISPLAYS_FILE` names one: for trying out several of them on
/// a computer that has one. Development builds only. The file is read with every call, so changing it is
/// like plugging a display in or out. `None` leaves it to Windows.
fn pretended() -> Option<Vec<Display>> {
    if !cfg!(debug_assertions) {
        return None;
    }
    let file = std::env::var_os("WOWOS_DISPLAYS_FILE")?;
    // A file that cannot be read this moment (it is being written) says what Windows says while it is
    // changing the displays: nothing.
    Some(std::fs::read_to_string(file).map(|text| parse_pretended(&text)).unwrap_or_default())
}

/// Reads one display from each line, the main one first: `left,top,width,height,scale`, all in physical
/// pixels but the last, and optionally `,taskbar`, the height of the taskbar it pretends to have at the
/// bottom. Lines that are none of this are left out.
fn parse_pretended(text: &str) -> Vec<Display> {
    let mut list: Vec<Display> = Vec::new();
    for line in text.lines() {
        let parts: Vec<&str> = line.split(',').map(str::trim).collect();
        let whole = |index: usize| parts.get(index).and_then(|part| part.parse::<i32>().ok());
        let (Some(left), Some(top), Some(width), Some(height)) = (whole(0), whole(1), whole(2), whole(3)) else { continue };
        let Some(scale) = parts.get(4).and_then(|part| part.parse::<f64>().ok()).filter(|s| (0.5..=8.0).contains(s)) else { continue };
        if width <= 0 || height <= 0 {
            continue;
        }
        let bounds = PxRect::from_size(left, top, width, height);
        let taskbar = whole(5).unwrap_or(0).clamp(0, height);
        list.push(Display {
            id: format!("PRETEND{}", list.len() + 1),
            primary: list.is_empty(),
            scale,
            text: 1.0,
            bounds,
            work: PxRect { bottom: bounds.bottom - taskbar, ..bounds },
            handle: 0,
        });
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A display of 1920 by 1200, one of 2560 by 1440 to its right and a little higher, and one below the first.
    const DESK: [PxRect; 3] = [PxRect::new(0, 0, 1920, 1200), PxRect::new(1920, -200, 4480, 1240), PxRect::new(0, 1200, 1280, 1920)];

    #[test]
    fn a_window_is_on_the_display_that_holds_most_of_it() {
        assert_eq!(holding(&DESK, PxRect::new(100, 100, 900, 700)), Some(0));
        assert_eq!(holding(&DESK, PxRect::new(1700, 100, 2700, 700)), Some(1), "most of it is on the second");
        assert_eq!(holding(&DESK, PxRect::new(1200, 100, 2000, 700)), Some(0));
        // A maximised window reaches a few pixels over the edge of its display, which are on the next one.
        assert_eq!(holding(&DESK, PxRect::new(-10, -10, 1930, 1160)), Some(0));
        assert_eq!(holding(&DESK, PxRect::new(1910, -210, 4490, 1200)), Some(1));
        // Half and half: the one that comes first.
        assert_eq!(holding(&DESK, PxRect::new(1820, 100, 2020, 700)), Some(0));
    }

    #[test]
    fn a_window_on_no_display_is_on_none() {
        // Where Windows keeps a minimised window, and an empty one.
        assert_eq!(holding(&DESK, PxRect::new(-32000, -32000, -31840, -31972)), None);
        assert_eq!(holding(&DESK, PxRect::new(50, 50, 50, 50)), None);
        assert_eq!(holding(&DESK, PxRect::new(1920, 1240, 2500, 1500)), None, "in the corner between them");
        assert_eq!(holding(&[], PxRect::new(0, 0, 10, 10)), None);
    }

    #[test]
    fn a_point_is_on_one_display_or_none() {
        assert_eq!(at(&DESK, 0, 0), Some(0));
        assert_eq!(at(&DESK, 1919, 1199), Some(0));
        assert_eq!(at(&DESK, 1920, 0), Some(1));
        assert_eq!(at(&DESK, 0, 1200), Some(2));
        assert_eq!(at(&DESK, 1500, 1300), None);
        assert_eq!(at(&DESK, 0, -1), None);
    }

    #[test]
    fn the_virtual_screen_is_the_rectangle_around_all_of_them() {
        assert_eq!(around(&DESK), PxRect::new(0, -200, 4480, 1920));
        assert_eq!(around(&DESK[..1]), DESK[0]);
        assert_eq!(around(&[]), PxRect::default());
    }

    #[test]
    fn this_computer_has_displays_and_the_first_is_the_main_one() {
        // Not on a machine without a desktop, as a build server may be.
        let list = all();
        let Some(first) = list.first() else { return };
        assert_eq!(primary().as_ref(), Some(first));
        assert!(first.primary, "the main display comes first");
        assert_eq!(list.iter().filter(|d| d.primary).count(), 1);
        assert!(first.bounds.contains(0, 0), "the main display holds the origin");
        for display in &list {
            assert!(!display.bounds.is_empty() && display.bounds.covers(&display.work, 0), "{display:?}");
            assert!((0.5..=18.0).contains(&display.scale) && (1.0..=2.25).contains(&display.text));
            assert!(!display.is_pretend());
        }
    }

    #[test]
    fn pretend_displays_are_read_from_lines() {
        let text = "0,0,1920,1200,1.25,60\r\n1920, -200, 2560, 1440, 1\n\nnot a display\n0,0,0,10,1\n5,5,10,10\n5,5,10,10,0\n-800,0,800,600,2,9999\n";
        let list = parse_pretended(text);
        assert_eq!(list.len(), 3, "what is no display is left out: {list:?}");
        assert_eq!((list[0].id.as_str(), list[0].primary, list[0].scale), ("PRETEND1", true, 1.25));
        assert_eq!((list[0].bounds, list[0].work), (PxRect::new(0, 0, 1920, 1200), PxRect::new(0, 0, 1920, 1140)));
        assert_eq!((list[1].id.as_str(), list[1].primary, list[1].scale), ("PRETEND2", false, 1.0));
        assert_eq!((list[1].bounds, list[1].work), (PxRect::new(1920, -200, 4480, 1240), PxRect::new(1920, -200, 4480, 1240)));
        // More taskbar than display: all of it is taskbar, and nothing is negative.
        assert_eq!(list[2].work, PxRect::new(-800, 0, 0, 0));
        assert!(list.iter().all(Display::is_pretend));
        assert!(parse_pretended("").is_empty());
    }
}
