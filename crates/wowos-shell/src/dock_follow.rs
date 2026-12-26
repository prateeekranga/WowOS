//! When the dock goes to another display, or to another edge of its display.
//!
//! A dock that goes where it is called is called with the pointer: pushed against the edge of a display that does not
//! have the dock, and left to rest there for a moment. The dock then slides out of view where it is, is put in its new
//! place out of view, and slides in there. It goes to another edge in the same way, when that is chosen in Settings.

use crate::model::DockPosition;

/// How long the pointer has to rest at the edge, in milliseconds. One that only passes, on its way to something at
/// the edge or to a display below, is gone sooner.
pub const CALL_MS: u64 = 500;
/// How long the dock is given to slide out of view, in milliseconds. Its page takes 240 (`.dock.away` in Dock.svelte).
pub const LEAVE_MS: u64 = 300;
/// How long it is kept out of view at the most while it is put in its new place, in milliseconds.
pub const ARRIVE_MS: u64 = 2000;

/// Where the dock goes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goal {
    /// The display with this id.
    Display(String),
    /// This edge of the display it is on.
    Edge(DockPosition),
}

/// What is true at one instant.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Moment<'a> {
    /// The display that calls, by its id: the pointer is pushed against its edge. Never the one that has the dock.
    pub called_to: Option<&'a str>,
    /// The edge the dock is to be on.
    pub chosen: DockPosition,
    /// Something of the dock's own is open where it is, so it is not called away from there.
    pub busy: bool,
    /// An icon is held, or a button is down, as it is while something is dragged. The dock does not leave then.
    pub held: bool,
    /// The dock is out of view already.
    pub hidden: bool,
    /// The display that the dock has last been put on, and the edge of it, with all that is drawn there.
    pub on: Option<&'a str>,
    pub at: DockPosition,
}

impl Moment<'_> {
    fn is_at(&self, goal: &Goal) -> bool {
        match goal {
            Goal::Display(id) => self.on == Some(id.as_str()),
            Goal::Edge(edge) => self.at == *edge,
        }
    }
}

#[derive(Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Resting,
    Called { to: String, since: u64 },
    Leaving { to: Goal, since: u64 },
    Arriving { to: Goal, since: u64 },
}

/// Remembers how far the dock is on its way.
#[derive(Debug, Default)]
pub struct Follower {
    stage: Stage,
}

impl Follower {
    /// Whether the dock is to be out of view, because it is leaving or arriving.
    pub fn is_away(&self) -> bool {
        matches!(self.stage, Stage::Leaving { .. } | Stage::Arriving { .. })
    }

    /// Whether it has been called or is on its way.
    pub fn is_under_way(&self) -> bool {
        self.stage != Stage::Resting
    }

    /// Takes in one instant. Answers where the dock is to be put now: once for each time it goes. `now_ms` is any clock
    /// that only goes forwards.
    pub fn step(&mut self, now_ms: u64, moment: Moment) -> Option<Goal> {
        let called_to = moment.called_to.filter(|_| !moment.busy && !moment.held);
        let turns = moment.chosen != moment.at && !moment.held;
        let over = |since: u64, wait: u64| now_ms.saturating_sub(since) >= wait;
        let mut send = None;
        let mut leave = |to: Goal| {
            if !moment.hidden {
                return Stage::Leaving { to, since: now_ms };
            }
            send = Some(to.clone());
            Stage::Arriving { to, since: now_ms }
        };
        self.stage = match std::mem::take(&mut self.stage) {
            Stage::Resting | Stage::Called { .. } if turns => leave(Goal::Edge(moment.chosen)),
            Stage::Called { to, since } if called_to == Some(to.as_str()) => {
                if over(since, CALL_MS) { leave(Goal::Display(to)) } else { Stage::Called { to, since } }
            }
            Stage::Resting | Stage::Called { .. } => match called_to {
                Some(to) => Stage::Called { to: to.to_owned(), since: now_ms },
                None => Stage::Resting,
            },
            // From here on it goes, wherever the pointer is by now: a dock that turns round half way would only look broken.
            Stage::Leaving { to, since } if over(since, LEAVE_MS) => {
                // Another edge may have been chosen meanwhile.
                let to = if let Goal::Edge(_) = to { Goal::Edge(moment.chosen) } else { to };
                send = Some(to.clone());
                Stage::Arriving { to, since: now_ms }
            }
            Stage::Arriving { to, since } if moment.is_at(&to) || over(since, ARRIVE_MS) => Stage::Resting,
            under_way => under_way,
        };
        send
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: Moment = Moment {
        called_to: None,
        chosen: DockPosition::Bottom,
        busy: false,
        held: false,
        hidden: false,
        on: Some("one"),
        at: DockPosition::Bottom,
    };
    const CALLED: Moment = Moment { called_to: Some("two"), ..HERE };
    const TURNED: Moment = Moment { chosen: DockPosition::Left, ..HERE };

    fn display(id: &str) -> Option<Goal> {
        Some(Goal::Display(id.to_owned()))
    }

    #[test]
    fn a_dock_that_is_called_leaves_goes_and_arrives() {
        let mut dock = Follower::default();
        assert_eq!(dock.step(1000, HERE), None);
        assert!(!dock.is_under_way());
        assert_eq!(dock.step(2000, CALLED), None);
        assert_eq!(dock.step(2000 + CALL_MS - 1, CALLED), None);
        assert!(dock.is_under_way() && !dock.is_away(), "it is only being called");
        let leaving = 2000 + CALL_MS;
        assert_eq!(dock.step(leaving, CALLED), None);
        assert!(dock.is_away(), "out of view first");
        assert_eq!(dock.step(leaving + LEAVE_MS - 1, CALLED), None);
        assert_eq!(dock.step(leaving + LEAVE_MS, CALLED), display("two"));
        // It is told once, and stays out of view until it has been put there.
        assert_eq!(dock.step(leaving + LEAVE_MS + 20, CALLED), None);
        assert!(dock.is_away());
        assert_eq!(dock.step(leaving + LEAVE_MS + 60, Moment { on: Some("two"), ..HERE }), None);
        assert!(!dock.is_away() && !dock.is_under_way());
    }

    #[test]
    fn a_pointer_that_only_passes_does_not_call_it() {
        let mut dock = Follower::default();
        dock.step(0, CALLED);
        dock.step(CALL_MS - 1, CALLED);
        dock.step(CALL_MS, HERE);
        assert!(!dock.is_under_way());
        // The time at the edge is not added up.
        dock.step(CALL_MS + 1, CALLED);
        dock.step(2 * CALL_MS, CALLED);
        assert!(!dock.is_away());
        dock.step(2 * CALL_MS + 1, CALLED);
        assert!(dock.is_away());
    }

    #[test]
    fn going_on_to_a_third_display_starts_the_wait_again() {
        let mut dock = Follower::default();
        let third = Moment { called_to: Some("three"), ..HERE };
        dock.step(0, CALLED);
        dock.step(CALL_MS, third);
        assert!(!dock.is_away());
        dock.step(2 * CALL_MS, third);
        assert!(dock.is_away());
        assert_eq!(dock.step(2 * CALL_MS + LEAVE_MS, HERE), display("three"));
    }

    #[test]
    fn it_is_not_called_away_from_something_it_is_wanted_for() {
        let mut dock = Follower::default();
        let busy = Moment { busy: true, ..CALLED };
        dock.step(0, busy);
        dock.step(60_000, busy);
        assert!(!dock.is_under_way());
        // A button that goes down while the pointer rests there: a drag, or a click on something at the edge.
        dock.step(60_001, CALLED);
        dock.step(60_100, Moment { held: true, ..CALLED });
        assert!(!dock.is_under_way());
    }

    #[test]
    fn a_dock_that_is_out_of_view_goes_at_once() {
        let mut dock = Follower::default();
        let hidden = Moment { hidden: true, ..CALLED };
        dock.step(0, hidden);
        assert_eq!(dock.step(CALL_MS - 1, hidden), None);
        assert_eq!(dock.step(CALL_MS, hidden), display("two"));
        assert!(dock.is_away());
    }

    #[test]
    fn once_it_leaves_it_goes_wherever_the_pointer_is() {
        let mut dock = Follower::default();
        dock.step(0, CALLED);
        dock.step(CALL_MS, CALLED);
        assert_eq!(dock.step(CALL_MS + 10, HERE), None);
        assert_eq!(dock.step(CALL_MS + LEAVE_MS, Moment { busy: true, ..HERE }), display("two"));
    }

    #[test]
    fn a_dock_that_is_given_another_edge_goes_there_at_once() {
        let mut dock = Follower::default();
        dock.step(0, HERE);
        assert_eq!(dock.step(10, TURNED), None);
        assert!(dock.is_away(), "nobody has to wait for it to be called");
        assert_eq!(dock.step(10 + LEAVE_MS - 1, TURNED), None);
        assert_eq!(dock.step(10 + LEAVE_MS, TURNED), Some(Goal::Edge(DockPosition::Left)));
        assert_eq!(dock.step(10 + LEAVE_MS + 20, TURNED), None);
        assert!(dock.is_away());
        dock.step(10 + LEAVE_MS + 60, Moment { at: DockPosition::Left, ..TURNED });
        assert!(!dock.is_under_way());
        // Out of view already: there is nothing to wait for.
        let mut dock = Follower::default();
        assert_eq!(dock.step(0, Moment { hidden: true, ..TURNED }), Some(Goal::Edge(DockPosition::Left)));
    }

    #[test]
    fn the_edge_that_was_chosen_last_is_the_one_it_goes_to() {
        let mut dock = Follower::default();
        dock.step(0, TURNED);
        let right = Moment { chosen: DockPosition::Right, ..HERE };
        assert_eq!(dock.step(LEAVE_MS, right), Some(Goal::Edge(DockPosition::Right)));
        // Chosen again while it was being put there: it goes once more when it has arrived.
        let now = LEAVE_MS + 50;
        dock.step(now, Moment { at: DockPosition::Right, ..TURNED });
        dock.step(now + 16, Moment { at: DockPosition::Right, ..TURNED });
        assert_eq!(dock.step(now + 16 + LEAVE_MS, Moment { at: DockPosition::Right, ..TURNED }), Some(Goal::Edge(DockPosition::Left)));
        // Back to where it is, before it was out of view: it is put there again, and is there.
        let mut dock = Follower::default();
        dock.step(0, TURNED);
        assert_eq!(dock.step(LEAVE_MS, HERE), Some(Goal::Edge(DockPosition::Bottom)));
        dock.step(LEAVE_MS + 16, HERE);
        assert!(!dock.is_under_way());
    }

    #[test]
    fn it_does_not_change_its_edge_while_something_is_held() {
        let mut dock = Follower::default();
        dock.step(0, Moment { held: true, ..TURNED });
        assert!(!dock.is_under_way());
        // The menu that the edge was chosen in may still be open for an instant.
        dock.step(16, Moment { busy: true, ..TURNED });
        assert!(dock.is_away());
    }

    #[test]
    fn an_edge_that_is_chosen_while_a_display_calls_comes_first() {
        let mut dock = Follower::default();
        dock.step(0, CALLED);
        let both = Moment { chosen: DockPosition::Right, ..CALLED };
        dock.step(CALL_MS, both);
        assert_eq!(dock.step(CALL_MS + LEAVE_MS, both), Some(Goal::Edge(DockPosition::Right)));
    }

    #[test]
    fn a_dock_that_cannot_be_put_there_is_back_in_view_after_a_while() {
        // The display was unplugged at that very moment.
        let mut dock = Follower::default();
        dock.step(0, Moment { hidden: true, ..CALLED });
        assert!(dock.step(CALL_MS, Moment { hidden: true, ..CALLED }).is_some());
        assert_eq!(dock.step(CALL_MS + ARRIVE_MS - 1, HERE), None);
        assert!(dock.is_away());
        dock.step(CALL_MS + ARRIVE_MS, HERE);
        assert!(!dock.is_under_way());
    }

    #[test]
    fn the_dock_is_given_the_time_its_page_takes_to_slide_out() {
        let page = include_str!("../../../ui/src/surfaces/dock/Dock.svelte");
        let (_, away) = page.split_once(".dock.away {").expect("the rule for a dock that is away");
        let (_, slide) = away.split_once("inset 0.").expect("its slide");
        let hundredths: u64 = slide[..2].parse().expect("two digits after the point");
        assert!(hundredths * 10 < LEAVE_MS && LEAVE_MS < hundredths * 10 + 100);
    }
}
