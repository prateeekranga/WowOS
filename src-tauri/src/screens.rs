//! Which display has what: a menu bar on each of them, or on the main one only, and the dock on one.
//!
//! One function answers that (`arrangement`), from the displays, the settings and the display the dock was last
//! called to. The look thread, which places the surfaces, and the desk thread, which keeps room for them, each ask
//! it when they get to it, and so come to the same answer without waiting for each other.
//!
//! What the look thread found is kept in `Shared::screens` for everyone else: a menu, Search or Settings opens on
//! the display it was asked for on, at that display's scale.

use wowos_shell::displays::{self, Display};
use wowos_shell::layout::{Layout, layout};
use wowos_shell::model::{BarDisplays, DisplayInfo, DockDisplay, Settings};
use wowos_shell::util::hwnd;
use wowos_shell::{PxRect, surface};
use windows::Win32::Foundation::HWND;

use crate::store::{Shared, lock};

/// No more menu bars than this, however many displays there are. Each is a window and a page of its own.
pub const MAX_BARS: usize = 8;

/// The label of a menu bar's window, from its seat: the number of the display it is on, where 0 is the main one.
pub fn bar_label(seat: usize) -> String {
    if seat == 0 { "bar".to_owned() } else { format!("bar-{}", seat + 1) }
}

/// The seat of the menu bar with this label; `None` for any other surface.
pub fn seat_of(label: &str) -> Option<usize> {
    (0..MAX_BARS).find(|seat| bar_label(*seat) == label)
}

/// How many displays have a menu bar, which are the first so many, and the number of the one that has the dock.
/// `home` is the display the dock was last called to. It counts only while the dock may be called, and while that
/// display is there; the dock goes back to it when it is plugged in again.
pub fn arrangement(displays: &[Display], settings: &Settings, home: Option<&str>) -> (usize, usize) {
    let bars = match settings.bar.displays {
        BarDisplays::All => MAX_BARS,
        BarDisplays::Main => 1,
    };
    let dock = match settings.dock.display {
        DockDisplay::Main => None,
        DockDisplay::Pointer => displays.iter().position(|display| Some(display.id.as_str()) == home),
    };
    (bars.min(displays.len()), dock.unwrap_or(0))
}

/// A display, and where the bar and the dock are on it, or would be.
#[derive(Clone, Debug, PartialEq)]
pub struct Screen {
    pub display: Display,
    pub layout: Layout,
}

/// All displays, the main one first, and what is on them.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Screens {
    all: Vec<Screen>,
    bars: usize,
    dock: usize,
}

impl Screens {
    /// `free` says for a display which part of it the dock may use there.
    pub fn new(displays: Vec<Display>, settings: &Settings, home: Option<&str>, free: impl Fn(&Display) -> PxRect) -> Screens {
        let (bars, dock) = arrangement(&displays, settings, home);
        let screen = |(index, display): (usize, Display)| Screen {
            layout: layout(display.bounds, free(&display), index < bars, display.scale, settings),
            display,
        };
        Screens { all: displays.into_iter().enumerate().map(screen).collect(), bars, dock }
    }

    pub fn all(&self) -> &[Screen] {
        &self.all
    }

    /// The displays that have a menu bar: the main one, then the others.
    pub fn with_bar(&self) -> &[Screen] {
        &self.all[..self.bars.min(self.all.len())]
    }

    /// Where the menu bar on the display with this id ends, in physical pixels on the virtual screen. None for a display that has no bar,
    /// which Search then sits at the top of as if the bar had no height.
    pub fn bar_bottom(&self, id: &str) -> Option<i32> {
        self.with_bar().iter().find(|screen| screen.display.id == id).map(|screen| screen.layout.bar.bottom)
    }

    /// The display that has the dock.
    pub fn with_dock(&self) -> Option<&Screen> {
        self.all.get(self.dock)
    }

    /// The number of that display.
    pub fn dock_seat(&self) -> usize {
        self.dock
    }

    pub fn main(&self) -> Option<&Screen> {
        self.all.first()
    }

    pub fn several(&self) -> bool {
        self.all.len() > 1
    }

    /// The display that holds most of a rectangle; the main one when none holds any of it.
    pub fn holding(&self, rect: PxRect) -> Option<&Screen> {
        self.touched_by(rect).or(self.main())
    }

    fn touched_by(&self, rect: PxRect) -> Option<&Screen> {
        displays::holding(&self.bounds(), rect).map(|index| &self.all[index])
    }

    /// The display with this id; the main one when there is none, or none is asked for.
    pub fn named(&self, id: Option<&str>) -> Option<&Screen> {
        self.all.iter().find(|screen| Some(screen.display.id.as_str()) == id).or(self.main())
    }

    /// The display a person is working on, from where the window in front of them is and where their pointer is. The
    /// pointer decides while it is the desktop that is in front, or a window that is on no display.
    pub fn in_use(&self, front: Option<PxRect>, pointer: Option<(i32, i32)>) -> Option<&Screen> {
        let pointed_at = || pointer.and_then(|(x, y)| displays::at(&self.bounds(), x, y)).map(|index| &self.all[index]);
        front.and_then(|place| self.touched_by(place)).or_else(pointed_at).or(self.main())
    }

    pub fn bounds(&self) -> Vec<PxRect> {
        self.all.iter().map(|screen| screen.display.bounds).collect()
    }

    /// Whether these are the same displays, in the same places, of the same size and scale. The room that is left on
    /// them does not count: it changes with every strip that is kept for a bar or a dock.
    pub fn same_displays(&self, other: &Screens) -> bool {
        let same = |(a, b): (&Screen, &Screen)| {
            (&a.display.id, a.display.bounds, a.display.scale) == (&b.display.id, b.display.bounds, b.display.scale)
        };
        self.all.len() == other.all.len() && self.all.iter().zip(&other.all).all(same)
    }

    /// Their sizes and scales, for the log and the report.
    pub fn in_words(&self) -> String {
        let one = |screen: &Screen| format!("{}x{}@{}", screen.display.bounds.width(), screen.display.bounds.height(), screen.display.scale);
        self.all.iter().map(one).collect::<Vec<_>>().join(" ")
    }

    /// As the pages have them.
    pub fn infos(&self) -> Vec<DisplayInfo> {
        self.all.iter().map(|screen| screen.display.info()).collect()
    }
}

impl Shared {
    /// The display that a window of ours is on.
    pub fn screen_of(&self, window: HWND) -> Option<Screen> {
        let place = surface::bounds(window);
        lock(&self.screens).holding(place).cloned()
    }

    /// The display the person is working on, for what is opened with a key.
    pub fn screen_in_use(&self) -> Option<Screen> {
        let front = lock(&self.snapshot).front.window;
        let (place, pointer) = (front.map(|window| surface::bounds(hwnd(window))), surface::cursor());
        lock(&self.screens).in_use(place, pointer).cloned()
    }

    /// The display with this id, or the main one.
    pub fn screen_named(&self, id: Option<&str>) -> Option<Screen> {
        lock(&self.screens).named(id).cloned()
    }

    /// The label of the menu bar on the display with this id: the main one where that display has none, or its bar is not up yet.
    pub fn bar_on(&self, id: Option<&str>) -> String {
        let seat = lock(&self.screens).with_bar().iter().position(|screen| Some(screen.display.id.as_str()) == id);
        let up = |seat: &usize| self.bars.standing().iter().any(|bar| bar.seat == *seat && bar.ready);
        bar_label(seat.filter(up).unwrap_or(0))
    }

    /// The scale of the display that has the dock.
    pub fn dock_scale(&self) -> f64 {
        lock(&self.screens).with_dock().map_or(1.0, |screen| screen.display.scale)
    }
}

/// Displays for the tests of this program, side by side from left to right, each named by its number.
#[cfg(test)]
pub fn pretend(sizes: &[(i32, i32, f64)]) -> Vec<Display> {
    let mut left = 0;
    let display = |(index, &(width, height, scale)): (usize, &(i32, i32, f64))| {
        let bounds = PxRect::from_size(left, 0, width, height);
        left += width;
        Display { id: format!("D{}", index + 1), primary: index == 0, scale, text: 1.0, bounds, work: bounds, handle: index as isize + 1 }
    };
    sizes.iter().enumerate().map(display).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use wowos_shell::model::DockPosition;

    fn settings(bar: BarDisplays, dock: DockDisplay) -> Settings {
        let mut settings = Settings::default();
        settings.bar.displays = bar;
        settings.dock.display = dock;
        settings
    }

    fn screens(sizes: &[(i32, i32, f64)], settings: &Settings, home: Option<&str>) -> Screens {
        Screens::new(pretend(sizes), settings, home, |display| display.bounds)
    }

    const TWO: [(i32, i32, f64); 2] = [(1920, 1200, 1.25), (2560, 1440, 1.0)];

    #[test]
    fn a_bar_is_known_by_the_number_of_its_display() {
        assert_eq!([0, 1, 2].map(bar_label), ["bar", "bar-2", "bar-3"]);
        for seat in 0..MAX_BARS {
            assert_eq!(seat_of(&bar_label(seat)), Some(seat));
        }
        // Not every label that looks like one is one.
        for other in ["", "dock", "bar-", "bar-0", "bar-1", "bar-02", "bar-9", "bar-x", "bar2", "Bar", "bar-2 "] {
            assert_eq!(seat_of(other), None, "{other:?}");
        }
    }

    #[test]
    fn every_display_has_a_bar_and_the_main_one_has_the_dock() {
        let settings = Settings::default();
        assert_eq!(arrangement(&pretend(&TWO), &settings, None), (2, 0));
        assert_eq!(arrangement(&pretend(&TWO[..1]), &settings, None), (1, 0));
        // More displays than anyone has.
        assert_eq!(arrangement(&pretend(&[(100, 100, 1.0); 20]), &settings, None), (MAX_BARS, 0));
        // While Windows is changing them.
        assert_eq!(arrangement(&[], &settings, None), (0, 0));
    }

    #[test]
    fn with_the_bar_on_the_main_display_only_the_others_have_none() {
        let settings = settings(BarDisplays::Main, DockDisplay::Main);
        assert_eq!(arrangement(&pretend(&TWO), &settings, None), (1, 0));
        assert_eq!(arrangement(&[], &settings, None), (0, 0));
        assert_eq!(screens(&TWO, &settings, None).with_bar().len(), 1);
    }

    #[test]
    fn the_dock_is_where_it_was_called_to_only_if_it_may_be_called_and_that_display_is_there() {
        let follows = settings(BarDisplays::All, DockDisplay::Pointer);
        assert_eq!(arrangement(&pretend(&TWO), &follows, Some("D2")).1, 1);
        assert_eq!(arrangement(&pretend(&TWO), &follows, None).1, 0, "never called");
        assert_eq!(arrangement(&pretend(&TWO[..1]), &follows, Some("D2")).1, 0, "unplugged");
        assert_eq!(arrangement(&pretend(&TWO), &Settings::default(), Some("D2")).1, 0, "it stays on the main one");
    }

    #[test]
    fn the_bottom_of_a_bar_is_known_for_a_display_that_has_one() {
        let both = screens(&TWO, &settings(BarDisplays::All, DockDisplay::Main), None);
        assert_eq!((both.bar_bottom("D1"), both.bar_bottom("D2")), (Some(35), Some(28)));
        let main = screens(&TWO, &settings(BarDisplays::Main, DockDisplay::Main), None);
        assert_eq!((main.bar_bottom("D1"), main.bar_bottom("D2"), main.bar_bottom("D9")), (Some(35), None, None));
    }

    #[test]
    fn the_bar_and_the_dock_are_laid_out_for_the_display_they_are_on() {
        let screens = screens(&TWO, &settings(BarDisplays::All, DockDisplay::Pointer), Some("D2"));
        let bars: Vec<PxRect> = screens.with_bar().iter().map(|screen| screen.layout.bar).collect();
        assert_eq!(bars, [PxRect::new(0, 0, 1920, 35), PxRect::new(1920, 0, 4480, 28)], "28 CSS pixels at either scale");
        let dock = screens.with_dock().unwrap();
        assert_eq!((dock.display.id.as_str(), dock.layout.dock.left, dock.layout.dock.bottom), ("D2", 1920, 1440));
        assert_eq!(screens.dock_seat(), 1);
        // What the dock may use is asked for each display by itself: one may have a taskbar where another has none.
        let above = |display: &Display| PxRect { bottom: display.bounds.bottom - if display.primary { 60 } else { 0 }, ..display.bounds };
        let floors = Screens::new(pretend(&TWO), &Settings::default(), None, above);
        assert_eq!(floors.all().iter().map(|screen| screen.layout.dock.bottom).collect::<Vec<_>>(), [1140, 1440]);
    }

    #[test]
    fn a_dock_at_the_side_begins_under_the_menu_bar_where_there_is_one() {
        let mut settings = settings(BarDisplays::Main, DockDisplay::Main);
        settings.dock.position = DockPosition::Left;
        let screens = screens(&TWO, &settings, None);
        assert_eq!(screens.all().iter().map(|screen| (screen.layout.dock.left, screen.layout.dock.top)).collect::<Vec<_>>(), [(0, 35), (1920, 0)]);
    }

    #[test]
    fn a_window_and_a_name_are_on_the_main_display_when_they_are_on_none() {
        let screens = screens(&TWO, &Settings::default(), None);
        let id = |screen: Option<&Screen>| screen.map(|screen| screen.display.id.clone()).unwrap_or_default();
        assert_eq!(id(screens.holding(PxRect::new(1800, 0, 2900, 28))), "D2");
        assert_eq!(id(screens.holding(PxRect::new(-32000, -32000, -31000, -31000))), "D1");
        assert_eq!(id(screens.named(Some("D2"))), "D2");
        assert_eq!((id(screens.named(Some("D7"))), id(screens.named(None))), ("D1".into(), "D1".into()));
        assert!(Screens::default().holding(PxRect::new(0, 0, 10, 10)).is_none() && Screens::default().named(None).is_none());
    }

    #[test]
    fn the_display_in_use_is_that_of_the_window_in_front_and_with_the_desktop_in_front_that_of_the_pointer() {
        let screens = screens(&TWO, &Settings::default(), None);
        let id = |front, pointer| screens.in_use(front, pointer).map(|screen| screen.display.id.clone()).unwrap_or_default();
        let (here, there) = (PxRect::new(100, 100, 900, 700), PxRect::new(2000, 100, 2900, 700));
        assert_eq!(id(Some(there), Some((5, 5))), "D2", "the window counts, wherever the pointer is");
        assert_eq!(id(Some(here), Some((3000, 5))), "D1");
        assert_eq!(id(None, Some((3000, 5))), "D2");
        // A minimised window can be the one in front as far as Windows is concerned.
        assert_eq!(id(Some(PxRect::new(-32000, -32000, -31840, -31972)), Some((3000, 5))), "D2");
        assert_eq!(id(None, None), "D1", "the pointer cannot be read while the screen is locked");
        assert!(Screens::default().in_use(Some(here), Some((5, 5))).is_none());
    }

    #[test]
    fn a_strip_that_is_kept_for_the_dock_does_not_make_it_another_display() {
        let before = screens(&TWO, &Settings::default(), None);
        let mut displays = pretend(&TWO);
        displays[0].work.bottom -= 94;
        let after = Screens::new(displays.clone(), &Settings::default(), None, |display| display.bounds);
        assert!(before != after && before.same_displays(&after));
        assert_eq!(after.in_words(), "1920x1200@1.25 2560x1440@1");
        for change in [
            |d: &mut Vec<Display>| d[1].scale = 1.5,
            |d: &mut Vec<Display>| d[1].bounds = PxRect::new(1920, 0, 3840, 1080),
            |d: &mut Vec<Display>| d[1].id = "D3".into(),
            |d: &mut Vec<Display>| drop(d.pop()),
            |d: &mut Vec<Display>| d.reverse(),
        ] {
            let mut changed = displays.clone();
            change(&mut changed);
            assert!(!before.same_displays(&Screens::new(changed, &Settings::default(), None, |display| display.bounds)));
        }
    }
}
