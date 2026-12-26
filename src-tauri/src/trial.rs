//! The trial of a taskbar that is not there. A person who has started WowOS beside the taskbar (`--beside`) and switches "Hide the Windows
//! taskbar" on is not asked once and then left to it: the taskbar goes for a short time, and only an answer makes that last. This is
//! what Windows does after a change of the screen's resolution, and people know it.
//!
//! Only the core counts. The clock is the desk thread's, which looks at it every second while the taskbar is hidden and
//! has a timer for the very moment (`desk.rs`), so a page that is closed, hung or dead changes nothing: the taskbar comes
//! back when the time is out. Nothing is written into the settings before the person says Keep, so a computer that is
//! switched off in the middle of a trial starts as it was.
//!
//! This is only the state and its rules, with the time handed in, so that every rule can be tried without a clock, a
//! desktop or a thread.

use std::time::{Duration, Instant};

/// How long the taskbar stays away before it comes back by itself.
pub const LENGTH: Duration = Duration::from_secs(20);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Stage {
    #[default]
    Off,
    /// The person asked, and the desk has not tried to hide the taskbar yet. The time does not run: it is the person's to look at
    /// the desktop without a taskbar, and not to wait for the guard to start.
    Asked,
    /// The taskbar is hidden for the trial, until this moment.
    Running { until: Instant },
}

#[derive(Debug, Default)]
pub struct Trial {
    stage: Stage,
}

impl Trial {
    /// The person asks for a trial. Only from no trial: a second ask while one is asked for or runs is refused, and does not
    /// give more time, or a page could keep the taskbar away without ever being answered.
    pub fn ask(&mut self) -> bool {
        if self.stage != Stage::Off {
            return false;
        }
        self.stage = Stage::Asked;
        true
    }

    /// Whether it was asked for and the desk has not tried yet.
    pub fn is_asked(&self) -> bool {
        self.stage == Stage::Asked
    }

    /// The taskbar is hidden: the time begins at `now`. Only for a trial that was asked for and not ended since, so that a person
    /// who said Put It Back while the guard was starting is not given a trial by the desk that did not hear. Returns whether it
    /// began, and then when it ends.
    pub fn begin(&mut self, now: Instant) -> Option<Instant> {
        if self.stage != Stage::Asked {
            return None;
        }
        // A moment that cannot be reckoned is no moment at all: the trial is over as soon as it begins.
        let until = now.checked_add(LENGTH).unwrap_or(now);
        self.stage = Stage::Running { until };
        Some(until)
    }

    /// Ends it, however it ends: Put It Back, the time out, a refusal, the program ending. Returns whether there was one.
    pub fn end(&mut self) -> bool {
        std::mem::take(&mut self.stage) != Stage::Off
    }

    /// Ends it if its time is out at `now`. Returns whether it did.
    pub fn run_out(&mut self, now: Instant) -> bool {
        match self.stage {
            Stage::Running { until } if now >= until => self.end(),
            _ => false,
        }
    }

    /// Whether the taskbar is to be hidden for a trial at `now`: asked for, or running with time left.
    pub fn wants(&self, now: Instant) -> bool {
        match self.stage {
            Stage::Off => false,
            Stage::Asked => true,
            Stage::Running { until } => now < until,
        }
    }

    /// Whether it runs, with time left, at `now`: the question can be answered.
    pub fn runs(&self, now: Instant) -> bool {
        matches!(self.stage, Stage::Running { until } if now < until)
    }

    /// When the time is out, while it runs.
    pub fn until(&self) -> Option<Instant> {
        match self.stage {
            Stage::Running { until } => Some(until),
            _ => None,
        }
    }

    /// The whole seconds that are left at `now`, counting a part of a second as a whole one, so that the page does not say "0 seconds"
    /// for the last of them. None unless it runs with time left.
    pub fn left(&self, now: Instant) -> Option<u32> {
        let until = self.until().filter(|until| now < *until)?;
        let millis = until.saturating_duration_since(now).as_millis();
        Some(u32::try_from(millis.div_ceil(1000)).unwrap_or(u32::MAX))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(start: Instant, seconds: f64) -> Instant {
        start + Duration::from_secs_f64(seconds)
    }

    fn running(start: Instant) -> Trial {
        let mut trial = Trial::default();
        assert!(trial.ask());
        assert_eq!(trial.begin(start), Some(start + LENGTH));
        trial
    }

    #[test]
    fn there_is_no_trial_to_begin_with() {
        let now = Instant::now();
        let trial = Trial::default();
        assert!(!trial.wants(now) && !trial.runs(now) && !trial.is_asked());
        assert_eq!((trial.left(now), trial.until()), (None, None));
    }

    #[test]
    fn a_trial_asked_for_wants_the_taskbar_gone_but_does_not_run_yet() {
        let now = Instant::now();
        let mut trial = Trial::default();
        assert!(trial.ask());
        assert!(trial.is_asked() && trial.wants(now));
        assert!(!trial.runs(now), "the question is for a taskbar that is hidden");
        assert_eq!(trial.left(now), None);
        // However long the desk takes to get the guard going, the time does not run.
        assert!(trial.wants(at(now, 600.0)));
        assert!(!trial.run_out(at(now, 600.0)));
    }

    #[test]
    fn the_time_runs_from_the_moment_the_taskbar_is_hidden() {
        let start = Instant::now();
        let mut trial = Trial::default();
        trial.ask();
        let hidden = at(start, 3.0);
        assert_eq!(trial.begin(hidden), Some(hidden + LENGTH));
        assert_eq!(trial.left(hidden), Some(20));
        assert!(trial.runs(hidden) && trial.wants(hidden) && !trial.is_asked());
    }

    #[test]
    fn a_part_of_a_second_counts_as_a_whole_one_and_the_count_ends_with_the_trial() {
        let start = Instant::now();
        let trial = running(start);
        assert_eq!(trial.left(at(start, 0.0)), Some(20));
        assert_eq!(trial.left(at(start, 0.001)), Some(20));
        assert_eq!(trial.left(at(start, 3.0)), Some(17), "what the page says after three seconds");
        assert_eq!(trial.left(at(start, 3.2)), Some(17));
        assert_eq!(trial.left(at(start, 19.0)), Some(1));
        assert_eq!(trial.left(at(start, 19.999)), Some(1), "never 0 seconds while there is time");
        assert_eq!(trial.left(at(start, 20.0)), None);
        assert_eq!(trial.left(at(start, 25.0)), None);
    }

    #[test]
    fn it_runs_out_by_the_clock_and_not_a_moment_later_than_it_says() {
        let start = Instant::now();
        let mut trial = running(start);
        assert!(!trial.run_out(at(start, 19.999)));
        assert!(trial.runs(at(start, 19.999)) && trial.wants(at(start, 19.999)));
        // At the very moment it is over: nothing more is wanted, and nothing can be answered.
        assert!(!trial.runs(at(start, 20.0)) && !trial.wants(at(start, 20.0)));
        assert!(trial.run_out(at(start, 20.0)));
        assert!(!trial.wants(at(start, 20.0)), "and once it is out, it is gone for good");
        assert!(!trial.run_out(at(start, 21.0)), "it runs out once");
        assert!(trial.ask(), "another can be asked for then");
    }

    #[test]
    fn a_second_ask_does_not_give_more_time_or_start_another() {
        let start = Instant::now();
        let mut trial = Trial::default();
        assert!(trial.ask());
        assert!(!trial.ask(), "asked for already");
        trial.begin(start);
        assert!(!trial.ask(), "running already");
        assert_eq!(trial.until(), Some(start + LENGTH), "the clock is the first one's");
        assert_eq!(trial.left(at(start, 19.0)), Some(1));
    }

    #[test]
    fn begin_follows_an_ask_and_is_not_made_twice() {
        let start = Instant::now();
        let mut trial = Trial::default();
        assert_eq!(trial.begin(start), None, "nothing was asked for");
        trial.ask();
        trial.begin(start);
        assert_eq!(trial.begin(at(start, 5.0)), None, "the time is not set again by a second look at the same trial");
        assert_eq!(trial.until(), Some(start + LENGTH));
    }

    #[test]
    fn put_it_back_ends_it_whenever_it_comes() {
        let start = Instant::now();
        let mut asked = Trial::default();
        asked.ask();
        assert!(asked.end());
        assert!(!asked.wants(start), "nothing is hidden for it");
        assert_eq!(asked.begin(start), None, "a desk that has not heard cannot begin it");
        let mut trial = running(start);
        assert!(trial.end());
        assert!(!trial.end(), "nothing is there to end the second time");
        assert!(!trial.wants(at(start, 1.0)) && trial.left(at(start, 1.0)).is_none());
    }
}
