//! Drawing a picture on several threads and handing it over strip by strip, in order, with a bounded amount held at any time.

use crate::Picture;
use std::ops::ControlFlow;
use std::sync::{Condvar, Mutex, MutexGuard};

/// The most threads [`Picture::paint`] starts, whatever it is asked for: more than this never draws faster, and a number that came from
/// somewhere it should not have must not make the system refuse a thread (which would end the program).
const MOST_THREADS: usize = 64;

/// Whole rows of a picture, from row `first`: `rows` of them, three bytes a pixel, blue first.
#[derive(Clone, Copy, Debug)]
pub struct Strip<'a> {
    pub first: u32,
    pub rows: u32,
    pub bytes: &'a [u8],
}

/// How [`Picture::paint`] ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Painted {
    /// Every strip was handed over.
    All,
    /// The sink said stop. No strip was handed over after that, and every thread is gone.
    Stopped,
}

struct State {
    /// The next strip nobody has taken yet.
    claimed: usize,
    /// How many strips the sink has had, so the next one it gets is this number.
    given: usize,
    /// Drawn strips, by number, waiting for their turn.
    ready: Vec<Option<Vec<u8>>>,
    /// Buffers that have been handed over and can be used again.
    spare: Vec<Vec<u8>>,
    stop: bool,
    /// A drawing thread has panicked. That cannot happen with any order, but a program that does not abort on a panic must not hang.
    failed: bool,
}

/// Tells the others when a drawing thread ends by a panic, so that nobody waits for a strip that will never come.
struct Watch<'a>(&'a (Mutex<State>, Condvar));

impl Drop for Watch<'_> {
    fn drop(&mut self) {
        if std::thread::panicking() {
            let mut state = locked(self.0);
            state.failed = true;
            self.0.1.notify_all();
        }
    }
}

/// Sends the drawing threads away when the thread that hands the strips over leaves, however it leaves: a sink that panics would
/// otherwise leave them waiting for a taker for ever, and the scope that holds them would never end.
struct Leaving<'a>(&'a (Mutex<State>, Condvar));

impl Drop for Leaving<'_> {
    fn drop(&mut self) {
        locked(self.0).stop = true;
        self.0.1.notify_all();
    }
}

fn locked(shared: &(Mutex<State>, Condvar)) -> MutexGuard<'_, State> {
    shared.0.lock().unwrap_or_else(|e| e.into_inner())
}

impl Picture {
    /// Draws the picture in strips of `rows_in_a_strip` rows (the last one may have fewer) on `threads` threads (no more than there are
    /// strips, and no more than 64), and gives each strip to `sink`, on the calling thread, in order. At most two strips for each thread are
    /// alive at a time, the one that `sink` is looking at included, so an 8192 by 8192 picture needs a few megabytes beyond what the picture
    /// shares and not its 200. When `sink` answers `Break` the threads stop within one strip and no more strips are given.
    ///
    /// The threads run at the priority Windows gives a new thread. A caller that wants them low uses [`paint_with`](Picture::paint_with).
    pub fn paint(&self, threads: usize, rows_in_a_strip: u32, sink: impl FnMut(Strip<'_>) -> ControlFlow<()>) -> Painted {
        self.paint_with(threads, rows_in_a_strip, &|| {}, sink)
    }

    /// As [`paint`](Picture::paint), and `at_start` runs once on each drawing thread before it draws anything. The painter has no
    /// Windows and no unsafe code, so lowering a thread's priority is the caller's to do there. The calling thread, which runs `sink`,
    /// is not one of them: it is the caller's own.
    pub fn paint_with(
        &self,
        threads: usize,
        rows_in_a_strip: u32,
        at_start: &(dyn Fn() + Sync),
        mut sink: impl FnMut(Strip<'_>) -> ControlFlow<()>,
    ) -> Painted {
        let height = self.height();
        let rows = rows_in_a_strip.clamp(1, height);
        let count = height.div_ceil(rows) as usize;
        let workers = threads.clamp(1, count.min(MOST_THREADS));
        let width_bytes = self.width() as usize * 3;
        let state = State { claimed: 0, given: 0, ready: (0..count).map(|_| None).collect(), spare: Vec::new(), stop: false, failed: false };
        let shared = (Mutex::new(state), Condvar::new());
        let (_, change) = &shared;
        let mut outcome = Painted::All;
        std::thread::scope(|scope| {
            for _ in 0..workers {
                scope.spawn(|| {
                    let _watch = Watch(&shared);
                    at_start();
                    loop {
                        let (index, mut buffer) = {
                            let mut state = locked(&shared);
                            // A strip is taken only while fewer than two for each thread are alive.
                            while !state.stop && state.claimed < count && state.claimed >= state.given + 2 * workers {
                                state = change.wait(state).unwrap_or_else(|e| e.into_inner());
                            }
                            if state.stop || state.claimed >= count {
                                return;
                            }
                            state.claimed += 1;
                            debug_assert!(state.claimed - state.given <= 2 * workers, "more strips alive than two for each thread");
                            (state.claimed - 1, state.spare.pop().unwrap_or_default())
                        };
                        let first = index as u32 * rows;
                        let strip_rows = rows.min(height - first);
                        buffer.clear();
                        buffer.resize(strip_rows as usize * width_bytes, 0);
                        self.rows(first, &mut buffer);
                        locked(&shared).ready[index] = Some(buffer);
                        change.notify_all();
                    }
                });
            }
            let _leaving = Leaving(&shared);
            for index in 0..count {
                let buffer = {
                    let mut state = locked(&shared);
                    loop {
                        if let Some(buffer) = state.ready[index].take() {
                            break buffer;
                        }
                        if state.failed {
                            // The scope ends with that thread's panic, as it should.
                            return;
                        }
                        state = change.wait(state).unwrap_or_else(|e| e.into_inner());
                    }
                };
                let first = index as u32 * rows;
                let flow = sink(Strip { first, rows: (buffer.len() / width_bytes) as u32, bytes: &buffer });
                let mut state = locked(&shared);
                state.given = index + 1;
                state.spare.push(buffer);
                if flow.is_break() {
                    state.stop = true;
                    outcome = Painted::Stopped;
                }
                drop(state);
                change.notify_all();
                if outcome == Painted::Stopped {
                    return;
                }
            }
        });
        outcome
    }
}
