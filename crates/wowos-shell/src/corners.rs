//! Corners of a display that do something when the pointer is pushed into them.
//!
//! The program looks at the pointer many times a second and tells a [`Watcher`], which says when a corner has been asked
//! for: when the pointer has been held in it for a moment with no button down. The corner counts again only once the
//! pointer has gone away from it. So a window that is dragged there, a click on something that is in the corner and a
//! hand that rests on the mouse do nothing, and neither does a pointer that is there already when the program starts or
//! the computer is unlocked.

use crate::PxRect;
use crate::model::{CornerAction, CornerSettings};

/// How far from the last pixel of a corner the pointer still counts as pushed into it, and how far it has to go from
/// there to count as gone, in physical pixels.
const WITHIN: i32 = 2;
const GONE: i32 = 48;
/// How long the pointer has to be there, in milliseconds.
pub const HOLD_MS: u64 = 120;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Corner {
    const ALL: [Corner; 4] = [Corner::TopLeft, Corner::TopRight, Corner::BottomLeft, Corner::BottomRight];

    /// The last pixel of a display in this corner, and the step that leads out of the display there, across and down.
    fn end(self, display: PxRect) -> ((i32, i32), (i32, i32)) {
        let (left, right) = ((display.left, -1), (display.right - 1, 1));
        let (top, bottom) = ((display.top, -1), (display.bottom - 1, 1));
        let ((x, out_x), (y, out_y)) = match self {
            Corner::TopLeft => (left, top),
            Corner::TopRight => (right, top),
            Corner::BottomLeft => (left, bottom),
            Corner::BottomRight => (right, bottom),
        };
        ((x, y), (out_x, out_y))
    }

    /// What the settings have this corner do.
    pub fn action(self, settings: &CornerSettings) -> CornerAction {
        match self {
            Corner::TopLeft => settings.top_left,
            Corner::TopRight => settings.top_right,
            Corner::BottomLeft => settings.bottom_left,
            Corner::BottomRight => settings.bottom_right,
        }
    }
}

fn is_near((x, y): (i32, i32), (to_x, to_y): (i32, i32), reach: i32) -> bool {
    x.abs_diff(to_x) <= reach as u32 && y.abs_diff(to_y) <= reach as u32
}

/// The corner the pointer is pushed into: the number of its display, which corner it is, and its last pixel. A corner
/// counts only where the pointer cannot go on, and not where another display begins beside it, above or below it, or
/// across from it.
fn at(displays: &[PxRect], pointer: (i32, i32)) -> Option<(usize, Corner, (i32, i32))> {
    let is_on_one = |x: i32, y: i32| displays.iter().any(|display| display.contains(x, y));
    displays.iter().enumerate().filter(|(_, display)| display.contains(pointer.0, pointer.1)).find_map(|(number, display)| {
        Corner::ALL.into_iter().find_map(|corner| {
            let ((x, y), (out_x, out_y)) = corner.end(*display);
            let goes_on = is_on_one(x + out_x, y) || is_on_one(x, y + out_y) || is_on_one(x + out_x, y + out_y);
            (is_near(pointer, (x, y), WITHIN) && !goes_on).then_some((number, corner, (x, y)))
        })
    })
}

/// What has become of the pointer's visit to a corner. A corner is known by its last pixel here, because displays come
/// and go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Visit {
    /// Where the pointer is has not been seen yet, or not since it could not be known.
    #[default]
    Unknown,
    /// It is in no corner.
    Nowhere,
    /// In this one since then.
    Since(u64, (i32, i32)),
    /// This one has been asked for, or the visit does not count. Nothing more happens until the pointer has gone away.
    Spent((i32, i32)),
}

/// Remembers the pointer's last visit to a corner.
#[derive(Debug, Default)]
pub struct Watcher {
    visit: Visit,
    /// The last look found a button down, or something else that keeps a visit from counting.
    was_barred: bool,
}

impl Watcher {
    /// Takes in one look at the pointer and says which corner has just been asked for, with the number of its display.
    /// `barred` keeps the visit from counting: a button is down, or something is open that the pointer is busy with.
    /// `now_ms` is any clock that only goes forwards.
    pub fn step(&mut self, now_ms: u64, displays: &[PxRect], pointer: (i32, i32), barred: bool) -> Option<(usize, Corner)> {
        let was_barred = std::mem::replace(&mut self.was_barred, barred);
        let mut asked_for = None;
        self.visit = match (self.visit, at(displays, pointer)) {
            (Visit::Spent(spent), None) if is_near(pointer, spent, GONE) => Visit::Spent(spent),
            (_, None) => Visit::Nowhere,
            (Visit::Unknown, Some((.., corner))) => Visit::Spent(corner),
            (Visit::Spent(spent), Some((.., corner))) if spent == corner => Visit::Spent(spent),
            // Also when the button came up on the way: a window thrown into the corner.
            (_, Some((.., corner))) if barred || was_barred => Visit::Spent(corner),
            (Visit::Since(since, there), Some((number, which, corner))) if there == corner => {
                if now_ms.saturating_sub(since) >= HOLD_MS {
                    asked_for = Some((number, which));
                    Visit::Spent(corner)
                } else {
                    self.visit
                }
            }
            (_, Some((.., corner))) => Visit::Since(now_ms, corner),
        };
        asked_for
    }

    /// Where the pointer is cannot be known at the moment: the computer is locked, for one.
    pub fn lost(&mut self) {
        *self = Watcher::default();
    }

    /// Whether the pointer is in a corner that is about to be asked for: look again soon.
    pub fn is_waiting(&self) -> bool {
        matches!(self.visit, Visit::Since(..))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: PxRect = PxRect::new(0, 0, 1920, 1200);
    const MIDDLE: (i32, i32) = (900, 600);

    /// A watcher that has seen the pointer away from all corners at time 0.
    fn ready() -> Watcher {
        let mut watcher = Watcher::default();
        assert_eq!(watcher.step(0, &[ONE], MIDDLE, false), None);
        watcher
    }

    /// Holds the pointer at one place for long enough, looked at every 16 ms, and says what was asked for.
    fn hold(watcher: &mut Watcher, from_ms: u64, displays: &[PxRect], pointer: (i32, i32)) -> Vec<(usize, Corner)> {
        (0..20).filter_map(|look| watcher.step(from_ms + look * 16, displays, pointer, false)).collect()
    }

    #[test]
    fn each_corner_is_asked_for_by_holding_the_pointer_in_it() {
        let ends = [
            ((0, 0), Corner::TopLeft),
            ((1919, 0), Corner::TopRight),
            ((0, 1199), Corner::BottomLeft),
            ((1919, 1199), Corner::BottomRight),
        ];
        for (end, corner) in ends {
            assert_eq!(hold(&mut ready(), 100, &[ONE], end), [(0, corner)], "{corner:?}: once, however long it is held");
        }
        // A pixel or two off, as a hand does it, is the same corner. Along an edge is not one.
        assert_eq!(hold(&mut ready(), 100, &[ONE], (2, 1)), [(0, Corner::TopLeft)]);
        for beside in [(3, 0), (0, 3), (960, 0), (0, 600), (1916, 1199), (1919, 1196)] {
            assert_eq!(hold(&mut ready(), 100, &[ONE], beside), [], "{beside:?}");
        }
    }

    #[test]
    fn it_takes_a_moment() {
        let mut watcher = ready();
        assert_eq!(watcher.step(1000, &[ONE], (0, 0), false), None);
        assert!(watcher.is_waiting());
        assert_eq!(watcher.step(1000 + HOLD_MS - 1, &[ONE], (0, 0), false), None);
        assert_eq!(watcher.step(1000 + HOLD_MS, &[ONE], (0, 0), false), Some((0, Corner::TopLeft)));
        assert!(!watcher.is_waiting());
        // Someone who only passes by does not ask for it, however often.
        let mut watcher = ready();
        for pass in 0..10 {
            assert_eq!(watcher.step(1000 + pass * 100, &[ONE], (0, 0), false), None);
            assert_eq!(watcher.step(1050 + pass * 100, &[ONE], (10, 10), false), None);
        }
    }

    #[test]
    fn the_pointer_has_to_go_away_before_the_corner_counts_again() {
        let mut watcher = ready();
        assert_eq!(hold(&mut watcher, 100, &[ONE], (0, 0)).len(), 1);
        // A hand on the mouse moves a little.
        for (look, place) in [(3, 3), (0, 0), (20, 40), (1, 0), (48, 48), (0, 0)].into_iter().enumerate() {
            assert_eq!(hold(&mut watcher, 1000 * (look as u64 + 1), &[ONE], place), [], "{place:?}");
        }
        assert_eq!(watcher.step(9000, &[ONE], (49, 0), false), None);
        assert_eq!(hold(&mut watcher, 9100, &[ONE], (0, 0)), [(0, Corner::TopLeft)]);
        // Another corner is another matter, even when it was never seen on its way there.
        assert_eq!(hold(&mut watcher, 10_000, &[ONE], (0, 1199)), [(0, Corner::BottomLeft)]);
    }

    #[test]
    fn nothing_that_is_done_with_a_button_down_counts() {
        // A window is dragged into the corner, held there and let go.
        let mut watcher = ready();
        assert_eq!(watcher.step(100, &[ONE], (40, 40), true), None);
        assert_eq!(watcher.step(116, &[ONE], (0, 0), true), None);
        assert_eq!(watcher.step(500, &[ONE], (0, 0), true), None);
        assert_eq!(hold(&mut watcher, 516, &[ONE], (0, 0)), []);
        // It is thrown there: the button comes up between two looks.
        let mut watcher = ready();
        assert_eq!(watcher.step(100, &[ONE], (400, 400), true), None);
        assert_eq!(hold(&mut watcher, 116, &[ONE], (0, 0)), []);
        // What is in the corner is clicked before the moment is over.
        let mut watcher = ready();
        assert_eq!(watcher.step(100, &[ONE], (0, 0), false), None);
        assert_eq!(watcher.step(150, &[ONE], (0, 0), true), None);
        assert_eq!(hold(&mut watcher, 166, &[ONE], (0, 0)), []);
        // A click somewhere else has nothing to do with a later visit.
        let mut watcher = ready();
        assert_eq!(watcher.step(100, &[ONE], MIDDLE, true), None);
        assert_eq!(watcher.step(116, &[ONE], MIDDLE, false), None);
        assert_eq!(hold(&mut watcher, 132, &[ONE], (0, 0)).len(), 1);
    }

    #[test]
    fn a_pointer_that_is_there_already_has_not_asked() {
        let mut watcher = Watcher::default();
        assert_eq!(hold(&mut watcher, 0, &[ONE], (0, 0)), [], "when the program starts");
        assert_eq!(watcher.step(1000, &[ONE], MIDDLE, false), None);
        assert_eq!(hold(&mut watcher, 1100, &[ONE], (0, 0)).len(), 1);
        // The corner has locked the computer; or the pointer was put there while it was locked.
        watcher.lost();
        assert_eq!(hold(&mut watcher, 60_000, &[ONE], (0, 0)), []);
        assert_eq!(watcher.step(61_000, &[ONE], MIDDLE, false), None);
        watcher.lost();
        assert_eq!(hold(&mut watcher, 90_000, &[ONE], (0, 0)), []);
    }

    #[test]
    fn a_corner_where_the_pointer_can_go_on_to_another_display_does_not_count() {
        // A laptop with a larger display to its right, their tops in line.
        let two = [ONE, PxRect::new(1920, 0, 4480, 1440)];
        let asked = |end| hold(&mut ready(), 100, &two, end);
        assert_eq!(asked((0, 0)), [(0, Corner::TopLeft)]);
        assert_eq!(asked((0, 1199)), [(0, Corner::BottomLeft)]);
        assert_eq!(asked((4479, 0)), [(1, Corner::TopRight)]);
        assert_eq!(asked((4479, 1439)), [(1, Corner::BottomRight)]);
        // Where they meet, the pointer goes from one to the other.
        for end in [(1919, 0), (1919, 1199), (1920, 0)] {
            assert_eq!(asked(end), [], "{end:?}");
        }
        // Below the laptop's bottom edge the larger display has a corner of its own.
        assert_eq!(asked((1920, 1439)), [(1, Corner::BottomLeft)]);
        // One above the other, and one that only touches the other's corner.
        let above = [ONE, PxRect::new(0, -1080, 1920, 0)];
        assert_eq!(hold(&mut ready(), 100, &above, (0, 0)), []);
        assert_eq!(hold(&mut ready(), 100, &above, (0, -1080)), [(1, Corner::TopLeft)]);
        let across = [ONE, PxRect::new(-1920, -1080, 0, 0)];
        assert_eq!(hold(&mut ready(), 100, &across, (0, 0)), []);
        assert_eq!(hold(&mut ready(), 100, &across, (-1, -1)), []);
    }

    #[test]
    fn without_a_display_there_is_no_corner() {
        assert_eq!(hold(&mut ready(), 100, &[], (0, 0)), []);
        assert_eq!(hold(&mut ready(), 100, &[ONE], (-1, 0)), [], "off the display");
    }

    #[test]
    fn a_corner_does_what_its_own_setting_says() {
        let settings = CornerSettings {
            top_left: CornerAction::AllWindows,
            top_right: CornerAction::Desktop,
            bottom_left: CornerAction::Lock,
            bottom_right: CornerAction::Search,
        };
        let actions = Corner::ALL.map(|corner| corner.action(&settings));
        assert_eq!(actions, [CornerAction::AllWindows, CornerAction::Desktop, CornerAction::Lock, CornerAction::Search]);
        assert!(settings.any() && !CornerSettings::default().any());
        assert!(CornerSettings { bottom_right: CornerAction::Apps, ..CornerSettings::default() }.any());
    }
}
