//! The menu bars of the displays other than the main one.
//!
//! They come and go with the displays: each is a window and a page of its own, made when a display is plugged in and
//! destroyed when it is gone. The main display's bar is not one of them. It is made at the start, with the dock, and
//! stays, and everything that has to work before the taskbar may be taken rests on that one (see `watchdog.rs`).
//!
//! The look thread says how many are wanted, puts each in its place and shows it once its page has loaded. A window is
//! made on a thread of its own, because making one waits for the main thread.

use std::sync::{Arc, Mutex};
use std::thread;

use wowos_shell::util::hwnd;
use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::HWND;

use crate::screens::bar_label;
use crate::store::{Shared, lock};

/// A window that could not be made so many times in a row is not tried again while its display is there.
const MOST_FAILURES: u32 = 3;

#[derive(Debug, Default)]
struct Bar {
    /// Which making this is. A display that goes and comes back has a new bar, and the thread that was still making the old
    /// one must not take the new one for its own.
    number: u64,
    making: bool,
    /// The native window, 0 until it is made.
    window: isize,
    /// Its page has loaded and is listening.
    loaded: bool,
    /// It has been put in its place.
    placed: bool,
    failures: u32,
}

/// The bars in the order of their displays. The first is on the second display.
#[derive(Debug, Default)]
struct Row {
    bars: Vec<Bar>,
    last: u64,
}

impl Row {
    fn bar(&mut self, seat: usize) -> Option<&mut Bar> {
        self.bars.get_mut(seat.checked_sub(1)?)
    }

    /// Makes room for `wanted` bars and forgets any beyond. Says which windows are to go, by their seats, and which are to be
    /// made, by their seats and the numbers of the makings.
    fn fit(&mut self, wanted: usize) -> (Vec<usize>, Vec<(usize, u64)>) {
        let beyond = self.bars.split_off(wanted.min(self.bars.len()));
        let go = beyond.iter().enumerate().filter(|(_, bar)| bar.window != 0).map(|(index, _)| wanted + index + 1).collect();
        self.bars.resize_with(wanted, Bar::default);
        let mut make = Vec::new();
        for (index, bar) in self.bars.iter_mut().enumerate() {
            if bar.window == 0 && !bar.making && bar.failures < MOST_FAILURES {
                self.last += 1;
                (bar.number, bar.making) = (self.last, true);
                make.push((index + 1, bar.number));
            }
        }
        (go, make)
    }

    /// Whether the making `number` for this seat is still wanted.
    fn wants(&mut self, seat: usize, number: u64) -> bool {
        self.bar(seat).is_some_and(|bar| bar.making && bar.number == number)
    }

    /// The making `number` has come to an end, with a window or without. False when nobody wants it any more.
    fn made(&mut self, seat: usize, number: u64, window: Option<isize>) -> bool {
        if !self.wants(seat, number) {
            return false;
        }
        if let Some(bar) = self.bar(seat) {
            bar.making = false;
            match window {
                Some(window) => (bar.window, bar.failures) = (window, 0),
                None => bar.failures += 1,
            }
        }
        true
    }
}

/// A further bar that has its window.
#[derive(Clone, Copy, Debug)]
pub struct Standing {
    pub seat: usize,
    pub window: HWND,
    /// Its page has loaded and it is in its place, so it can be shown.
    pub ready: bool,
}

#[derive(Default)]
pub struct Bars {
    row: Mutex<Row>,
}

impl Bars {
    /// Sees to it that there are `wanted` bars besides the main one. Does not wait for any of them.
    pub fn fit(&self, shared: &Arc<Shared>, wanted: usize) {
        let (go, make) = lock(&self.row).fit(wanted);
        for seat in go {
            log::info!("{}: its display has no bar any more", bar_label(seat));
            destroy(&shared.app, seat);
        }
        for (seat, number) in make {
            let maker = shared.clone();
            let spawned = thread::Builder::new().name("wowos-bar-make".into()).spawn(move || make_one(&maker, seat, number));
            if let Err(error) = spawned {
                log::error!("cannot create {}: the thread that makes it could not be started ({error})", bar_label(seat));
                lock(&self.row).made(seat, number, None);
            }
        }
    }

    /// The page of the bar on this seat has loaded and is listening. A page that is loaded again says so again.
    pub fn loaded(&self, seat: usize) {
        if let Some(bar) = lock(&self.row).bar(seat) {
            bar.loaded = true;
        }
    }

    /// The bar on this seat has been put in its place.
    pub fn placed(&self, seat: usize) {
        if let Some(bar) = lock(&self.row).bar(seat) {
            bar.placed = true;
        }
    }

    /// Those that have their windows.
    pub fn standing(&self) -> Vec<Standing> {
        let row = lock(&self.row);
        let there = row.bars.iter().enumerate().filter(|(_, bar)| bar.window != 0);
        there.map(|(index, bar)| Standing { seat: index + 1, window: hwnd(bar.window), ready: bar.loaded && bar.placed }).collect()
    }
}

fn destroy(app: &AppHandle, seat: usize) {
    if let Some(window) = app.get_webview_window(&bar_label(seat)) {
        let _ = window.destroy();
    }
}

fn make_one(shared: &Arc<Shared>, seat: usize, number: u64) {
    let label = bar_label(seat);
    crate::wait_until_gone(&shared.app, &label);
    // The display may have gone in the meantime.
    if !lock(&shared.bars.row).wants(seat, number) {
        return;
    }
    let made = match crate::create_surface(&shared.app, &label, false) {
        Ok(window) => Some(window),
        Err(error) => {
            log::error!("cannot create {label}: {error}");
            None
        }
    };
    if lock(&shared.bars.row).made(seat, number, made) {
        // The look puts it in its place, and shows it when its page has loaded.
        shared.nudge.poke();
    } else if made.is_some() {
        destroy(&shared.app, seat);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_is_made_once_for_each_further_display_and_goes_with_it() {
        let mut row = Row::default();
        assert_eq!(row.fit(0), (vec![], vec![]), "one display has only the main bar");
        assert_eq!(row.fit(2), (vec![], vec![(1, 1), (2, 2)]));
        assert_eq!(row.fit(2), (vec![], vec![]), "they are being made");
        assert!(row.made(1, 1, Some(71)) && row.made(2, 2, Some(72)));
        assert_eq!(row.fit(2), (vec![], vec![]), "they are there");
        // The last display goes: only its bar does.
        assert_eq!(row.fit(1), (vec![2], vec![]));
        assert_eq!(row.fit(0), (vec![1], vec![]));
        // And comes back.
        assert_eq!(row.fit(1), (vec![], vec![(1, 3)]));
    }

    #[test]
    fn a_bar_whose_display_went_while_it_was_being_made_is_not_taken_for_the_next_one() {
        let mut row = Row::default();
        assert_eq!(row.fit(1).1, [(1, 1)]);
        // Nothing to destroy yet: the thread that is making it finds that nobody wants it.
        assert_eq!(row.fit(0), (vec![], vec![]));
        assert!(!row.wants(1, 1) && !row.made(1, 1, Some(71)));
        // The display is back before the first one is finished.
        assert_eq!(row.fit(1).1, [(1, 2)]);
        assert!(!row.made(1, 1, Some(71)), "the old making is not the new one");
        assert!(row.wants(1, 2) && row.made(1, 2, Some(72)));
        assert_eq!(row.bars[0].window, 72);
        assert!(!row.wants(1, 2), "it is done");
    }

    #[test]
    fn a_window_that_cannot_be_made_is_tried_three_times_and_again_after_its_display_was_away() {
        let mut row = Row::default();
        for number in 1..=3 {
            assert_eq!(row.fit(1).1, [(1, number)]);
            assert!(row.made(1, number, None));
        }
        assert_eq!(row.fit(1), (vec![], vec![]));
        row.fit(0);
        assert_eq!(row.fit(1).1, [(1, 4)]);
    }

    #[test]
    fn a_bar_can_be_shown_once_its_page_has_loaded_and_it_is_in_its_place() {
        let bars = Bars::default();
        lock(&bars.row).fit(1);
        assert!(bars.standing().is_empty(), "it has no window yet");
        // A page can load before the thread that made its window has noted it down.
        bars.loaded(1);
        lock(&bars.row).made(1, 1, Some(71));
        let seen = || bars.standing().iter().map(|bar| (bar.seat, bar.window.0 as isize, bar.ready)).collect::<Vec<_>>();
        assert_eq!(seen(), [(1, 71, false)]);
        bars.placed(1);
        assert_eq!(seen(), [(1, 71, true)]);
        // The main bar is none of these, and neither is one that is not there.
        for seat in [0, 2, usize::MAX] {
            bars.loaded(seat);
            bars.placed(seat);
        }
        assert_eq!(seen(), [(1, 71, true)]);
    }
}
