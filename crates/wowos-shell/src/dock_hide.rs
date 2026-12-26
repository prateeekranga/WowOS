//! When a dock that hides itself is in view.
//!
//! The rule is the familiar one: the dock slides away a moment after the pointer leaves it, and
//! comes back when the pointer is pushed against the edge of the screen it lives on. In the
//! "covered" setting it only does so while a window lies over its place. It never leaves while
//! something of its own is open, and it comes out while it has something to say. The person sets how long the dock stays after the pointer
//! leaves it, and how long the pointer must press against the edge before it comes out again.

use crate::model::{DockAutoHide, DockSettings};

/// How long the two waits are, in milliseconds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pace {
    /// How long the pointer must press against the edge before a dock that is away comes out. 0 for at once, as it always was.
    pub show_ms: u64,
    /// How long the dock stays after the pointer leaves it.
    pub hide_ms: u64,
}

impl Pace {
    /// The waits that the settings ask for, kept inside what they allow.
    pub fn of(dock: &DockSettings) -> Pace {
        Pace { show_ms: u64::from(dock.show_delay.min(1500)), hide_ms: u64::from(dock.hide_delay.clamp(100, 5000)) }
    }
}

impl Default for Pace {
    /// What the settings are at first.
    fn default() -> Self {
        Pace::of(&DockSettings::default())
    }
}

/// What is true at one instant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment {
    /// The pointer is on the dock.
    pub on_dock: bool,
    /// The pointer is pushed against the edge of the screen the dock lives on.
    pub at_edge: bool,
    /// A window of the app in front lies over the dock's place.
    pub covered: bool,
    /// Something of the dock's own is open (its menu, or the App Grid), or it has something to say.
    pub busy: bool,
}

/// Remembers whether the dock is away, since when the pointer has been elsewhere, and since when it has pressed against the edge.
#[derive(Debug, Default)]
pub struct Hider {
    hidden: bool,
    left_at: Option<u64>,
    edge_since: Option<u64>,
}

impl Hider {
    pub fn is_hidden(&self) -> bool {
        self.hidden
    }

    /// Whether one of the two waits is running: the dock is about to leave, or about to come out. The loop that watches the pointer looks
    /// often enough to end it on time while this is so, and rests while it is not.
    pub fn is_waiting(&self) -> bool {
        self.left_at.is_some() || self.edge_since.is_some()
    }

    /// Takes in one instant and says whether the dock should now be away. `now_ms` is any clock
    /// that only goes forwards. A wait that has begun is judged by the `pace` of this instant, so that a change of it counts at once.
    pub fn step(&mut self, mode: DockAutoHide, pace: Pace, now_ms: u64, moment: Moment) -> bool {
        let may_hide = match mode {
            DockAutoHide::Never => false,
            DockAutoHide::Always => true,
            DockAutoHide::Covered => moment.covered,
        };
        if !may_hide || moment.busy {
            self.hidden = false;
            self.left_at = None;
            self.edge_since = None;
        } else if self.hidden {
            // Away: only the edge brings it back, once the pointer has stayed there for the time it is asked to. The dock is not there to
            // be pointed at. A pointer that leaves the edge on the way starts the wait again the next time.
            if moment.at_edge {
                let since = *self.edge_since.get_or_insert(now_ms);
                if now_ms.saturating_sub(since) >= pace.show_ms {
                    self.hidden = false;
                    self.edge_since = None;
                }
            } else {
                self.edge_since = None;
            }
        } else if moment.on_dock || moment.at_edge {
            self.left_at = None;
        } else {
            let left = *self.left_at.get_or_insert(now_ms);
            if now_ms.saturating_sub(left) >= pace.hide_ms {
                self.hidden = true;
                self.left_at = None;
            }
        }
        self.hidden
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const AWAY: Moment = Moment { on_dock: false, at_edge: false, covered: false, busy: false };
    const ON: Moment = Moment { on_dock: true, ..AWAY };
    const EDGE: Moment = Moment { at_edge: true, ..AWAY };
    /// What the settings are at first: out at once, away after 700 milliseconds.
    const USUAL: Pace = Pace { show_ms: 0, hide_ms: 700 };
    const LINGER_MS: u64 = USUAL.hide_ms;

    #[test]
    fn a_dock_set_never_to_hide_never_does() {
        let mut hider = Hider::default();
        assert!(!hider.step(DockAutoHide::Never, USUAL, 0, AWAY));
        assert!(!hider.step(DockAutoHide::Never, USUAL, 60_000, AWAY));
    }

    #[test]
    fn it_leaves_a_moment_after_the_pointer_does() {
        let mut hider = Hider::default();
        assert!(!hider.step(DockAutoHide::Always, USUAL, 1000, AWAY));
        assert!(!hider.step(DockAutoHide::Always, USUAL, 1000 + LINGER_MS - 1, AWAY));
        assert!(hider.step(DockAutoHide::Always, USUAL, 1000 + LINGER_MS, AWAY));
    }

    #[test]
    fn the_usual_pace_is_the_one_the_dock_always_had() {
        assert_eq!(Pace::default(), USUAL);
    }

    #[test]
    fn it_leaves_after_the_time_that_is_asked_for_whatever_it_is() {
        for hide_ms in [100, 200, 700, 2000, 5000] {
            let pace = Pace { hide_ms, ..USUAL };
            let mut hider = Hider::default();
            assert!(!hider.step(DockAutoHide::Always, pace, 10, AWAY));
            assert!(!hider.step(DockAutoHide::Always, pace, 10 + hide_ms - 1, AWAY), "{hide_ms}");
            assert!(hider.step(DockAutoHide::Always, pace, 10 + hide_ms, AWAY), "{hide_ms}");
        }
    }

    #[test]
    fn a_change_of_the_time_counts_for_a_wait_that_is_running() {
        let mut hider = Hider::default();
        hider.step(DockAutoHide::Always, Pace { hide_ms: 5000, ..USUAL }, 0, AWAY);
        assert!(!hider.step(DockAutoHide::Always, Pace { hide_ms: 5000, ..USUAL }, 1000, AWAY));
        // The person makes it shorter, and what has passed already is enough.
        assert!(hider.step(DockAutoHide::Always, Pace { hide_ms: 500, ..USUAL }, 1001, AWAY));
    }

    #[test]
    fn coming_back_to_the_dock_in_time_keeps_it() {
        let mut hider = Hider::default();
        hider.step(DockAutoHide::Always, USUAL, 0, AWAY);
        assert!(!hider.step(DockAutoHide::Always, USUAL, 500, ON));
        // The wait starts again from when the pointer next leaves.
        assert!(!hider.step(DockAutoHide::Always, USUAL, 900, AWAY));
        assert!(!hider.step(DockAutoHide::Always, USUAL, 900 + LINGER_MS - 1, AWAY));
        assert!(hider.step(DockAutoHide::Always, USUAL, 900 + LINGER_MS, AWAY));
    }

    #[test]
    fn only_the_edge_brings_it_back() {
        let mut hider = Hider::default();
        hider.step(DockAutoHide::Always, USUAL, 0, AWAY);
        assert!(hider.step(DockAutoHide::Always, USUAL, LINGER_MS, AWAY));
        // Pointing where the dock would be does nothing while it is away.
        assert!(hider.step(DockAutoHide::Always, USUAL, 5000, ON));
        assert!(!hider.step(DockAutoHide::Always, USUAL, 5001, EDGE));
        // And it stays while the pointer rests at the edge or moves onto it.
        assert!(!hider.step(DockAutoHide::Always, USUAL, 9000, EDGE));
        assert!(!hider.step(DockAutoHide::Always, USUAL, 9001, ON));
    }

    /// A dock that is away, from the moment `at` on.
    fn gone(pace: Pace, at: u64) -> Hider {
        let mut hider = Hider::default();
        hider.step(DockAutoHide::Always, pace, at, AWAY);
        assert!(hider.step(DockAutoHide::Always, pace, at + pace.hide_ms, AWAY));
        hider
    }

    #[test]
    fn it_comes_out_when_the_pointer_has_pressed_against_the_edge_for_the_time_that_is_asked() {
        for show_ms in [1, 100, 350, 1500] {
            let pace = Pace { show_ms, ..USUAL };
            let mut hider = gone(pace, 0);
            let t = 10_000;
            assert!(hider.step(DockAutoHide::Always, pace, t, EDGE), "the wait begins when it reaches the edge");
            assert!(hider.step(DockAutoHide::Always, pace, t + show_ms - 1, EDGE), "{show_ms}");
            assert!(!hider.step(DockAutoHide::Always, pace, t + show_ms, EDGE), "{show_ms}");
        }
    }

    #[test]
    fn without_a_wait_it_comes_out_at_the_first_look_at_the_edge() {
        let mut hider = gone(USUAL, 0);
        assert!(!hider.step(DockAutoHide::Always, USUAL, 5000, EDGE));
        assert!(!hider.is_waiting(), "nothing is left running");
    }

    #[test]
    fn a_pointer_that_leaves_the_edge_starts_the_wait_again() {
        let pace = Pace { show_ms: 350, ..USUAL };
        let mut hider = gone(pace, 0);
        assert!(hider.step(DockAutoHide::Always, pace, 5000, EDGE));
        assert!(hider.step(DockAutoHide::Always, pace, 5300, EDGE));
        assert!(hider.step(DockAutoHide::Always, pace, 5301, AWAY), "away from the edge: no wait");
        assert!(!hider.is_waiting());
        assert!(hider.step(DockAutoHide::Always, pace, 5400, EDGE), "a new wait");
        assert!(hider.step(DockAutoHide::Always, pace, 5749, EDGE));
        assert!(!hider.step(DockAutoHide::Always, pace, 5750, EDGE));
        // Over the place of the dock is not the edge, and does not count for it either.
        let mut hider = gone(pace, 0);
        assert!(hider.step(DockAutoHide::Always, pace, 6000, EDGE));
        assert!(hider.step(DockAutoHide::Always, pace, 6200, ON));
        assert!(hider.step(DockAutoHide::Always, pace, 6400, EDGE));
        assert!(!hider.step(DockAutoHide::Always, pace, 6750, EDGE));
    }

    #[test]
    fn something_of_its_own_brings_it_out_at_once_whatever_the_wait() {
        let pace = Pace { show_ms: 1500, ..USUAL };
        let mut hider = gone(pace, 0);
        assert!(!hider.step(DockAutoHide::Always, pace, 5000, Moment { busy: true, ..AWAY }));
        assert!(!hider.is_waiting());
        // And a setting that is switched off the same.
        let mut hider = gone(pace, 0);
        assert!(hider.step(DockAutoHide::Always, pace, 5000, EDGE));
        assert!(!hider.step(DockAutoHide::Never, pace, 5001, EDGE));
        assert!(!hider.is_waiting());
    }

    #[test]
    fn a_wait_is_running_while_it_is_about_to_leave_and_while_it_is_about_to_come_out_and_not_else() {
        let pace = Pace { show_ms: 350, ..USUAL };
        let mut hider = Hider::default();
        assert!(!hider.is_waiting());
        hider.step(DockAutoHide::Always, pace, 0, ON);
        assert!(!hider.is_waiting(), "the pointer is on it");
        hider.step(DockAutoHide::Always, pace, 100, AWAY);
        assert!(hider.is_waiting(), "about to leave");
        hider.step(DockAutoHide::Always, pace, 200, ON);
        assert!(!hider.is_waiting());
        hider.step(DockAutoHide::Always, pace, 300, AWAY);
        assert!(hider.step(DockAutoHide::Always, pace, 300 + pace.hide_ms, AWAY));
        assert!(!hider.is_waiting(), "away, and nobody at the edge");
        hider.step(DockAutoHide::Always, pace, 3000, EDGE);
        assert!(hider.is_waiting(), "about to come out");
        hider.step(DockAutoHide::Always, pace, 3000 + pace.show_ms, EDGE);
        assert!(!hider.is_hidden() && !hider.is_waiting());
        // A dock that never hides has no wait to run.
        let mut hider = Hider::default();
        hider.step(DockAutoHide::Never, pace, 0, AWAY);
        assert!(!hider.is_waiting());
    }

    #[test]
    fn the_time_is_kept_inside_what_the_settings_allow() {
        let dock = |show_delay, hide_delay| DockSettings { show_delay, hide_delay, ..DockSettings::default() };
        assert_eq!(Pace::of(&dock(0, 700)), USUAL);
        assert_eq!(Pace::of(&dock(350, 2000)), Pace { show_ms: 350, hide_ms: 2000 });
        assert_eq!(Pace::of(&dock(99_999, 0)), Pace { show_ms: 1500, hide_ms: 100 });
        assert_eq!(Pace::of(&dock(0, u32::MAX)), Pace { show_ms: 0, hide_ms: 5000 });
    }

    #[test]
    fn it_stays_while_something_of_its_own_is_open() {
        let mut hider = Hider::default();
        let menu_open = Moment { busy: true, ..AWAY };
        assert!(!hider.step(DockAutoHide::Always, USUAL, 0, menu_open));
        assert!(!hider.step(DockAutoHide::Always, USUAL, 60_000, menu_open));
        // Opening the App Grid brings an absent dock back.
        hider.step(DockAutoHide::Always, USUAL, 60_001, AWAY);
        assert!(hider.step(DockAutoHide::Always, USUAL, 61_000, AWAY));
        assert!(!hider.step(DockAutoHide::Always, USUAL, 61_001, menu_open));
    }

    #[test]
    fn the_covered_setting_hides_only_under_a_window() {
        let mut hider = Hider::default();
        let covered = Moment { covered: true, ..AWAY };
        assert!(!hider.step(DockAutoHide::Covered, USUAL, 0, AWAY));
        assert!(!hider.step(DockAutoHide::Covered, USUAL, 60_000, AWAY));
        assert!(!hider.step(DockAutoHide::Covered, USUAL, 60_001, covered));
        assert!(hider.step(DockAutoHide::Covered, USUAL, 60_001 + LINGER_MS, covered));
        // The window moves off: the dock is back at once.
        assert!(!hider.step(DockAutoHide::Covered, USUAL, 70_000, AWAY));
    }

    #[test]
    fn switching_the_setting_off_brings_it_back() {
        let mut hider = Hider::default();
        hider.step(DockAutoHide::Always, USUAL, 0, AWAY);
        assert!(hider.step(DockAutoHide::Always, USUAL, LINGER_MS, AWAY));
        assert!(!hider.step(DockAutoHide::Never, USUAL, LINGER_MS + 1, AWAY));
        assert!(!hider.is_hidden());
    }
}
