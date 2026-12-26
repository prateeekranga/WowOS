//! Reading the rows of one statement: which to keep, and how the reading ended.
//!
//! No unsafe code and no Windows calls live here. The rows come through [`RowSource`], which the
//! real index fills in `ole.rs` and the tests fill from a list, so the rules below (noise at the
//! head, the row cap, the deadline, a newer search taking over) can be tested without the index.

use std::time::Instant;

use windows::core::Error;

use super::{RawHit, is_noise};

/// Where the rows of one statement come from, a batch at a time.
pub(super) trait RowSource {
    /// The next few rows; an empty list says the rows are over. A row that could not be read
    /// (no name, a name that is not text, a name that is too long, or one the index would not give
    /// up) comes as `None`: the index did hand it over, so it counts toward the cap, but there is
    /// nothing to keep. A batch in which the index would not give up a single row is an error.
    fn next_batch(&mut self) -> Result<Vec<Option<RawHit>>, Error>;
}

/// What one reading may take.
pub(super) struct Limits {
    /// When the reading stops, whatever it has.
    pub deadline: Instant,
    /// Stop once this many rows worth ranking (not noise) are kept.
    pub want: usize,
    /// Stop after this many rows in all, noise included. It is the `TOP` of the statement: the
    /// index hands over no more than that, so reaching it says there may have been more.
    pub cap: usize,
}

/// How a reading ended. Only `Exhausted` means that every row the statement matches was seen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReadEnd {
    /// The index had no more rows: all of them were read.
    Exhausted,
    /// `want` rows were kept; there may be more.
    Enough,
    /// The time was up; there may be more.
    Deadline,
    /// `cap` rows were read; there may be more.
    Capped,
    /// The caller no longer wants the answer (a newer search took over).
    Stopped,
}

/// The rows kept, how many rows the index handed over to get them, and how the reading ended.
pub(super) struct Read {
    pub rows: Vec<RawHit>,
    /// Read by the tests and the live checks; the rounds go by `end`.
    #[allow(dead_code)]
    pub seen: usize,
    pub end: ReadEnd,
}

/// Reads batches until `want` rows are kept, the rows run out, `cap` rows have been read, the
/// deadline passes or `stop` says so. Rows nobody means (see [`is_noise`]) are set aside as they
/// come and do not count toward `want`, but they do count toward `cap`.
///
/// The deadline and `stop` are looked at before every batch, the first one included.
pub(super) fn read(source: &mut dyn RowSource, limits: &Limits, stop: &dyn Fn() -> bool) -> Result<Read, Error> {
    let mut rows = Vec::new();
    let mut seen = 0usize;
    loop {
        if stop() {
            return Ok(Read { rows, seen, end: ReadEnd::Stopped });
        }
        if Instant::now() >= limits.deadline {
            return Ok(Read { rows, seen, end: ReadEnd::Deadline });
        }
        let batch = source.next_batch()?;
        if batch.is_empty() {
            return Ok(Read { rows, seen, end: ReadEnd::Exhausted });
        }
        // Never more than the cap, as the statement itself would not hand over more.
        for row in batch.into_iter().take(limits.cap.saturating_sub(seen)) {
            seen += 1;
            if let Some(hit) = row {
                if !is_noise(hit.shown_name(), &hit.path, hit.attributes) {
                    rows.push(hit);
                }
            }
        }
        if rows.len() >= limits.want {
            return Ok(Read { rows, seen, end: ReadEnd::Enough });
        }
        if seen >= limits.cap {
            return Ok(Read { rows, seen, end: ReadEnd::Capped });
        }
    }
}

/// Rows from a list, for tests.
#[cfg(test)]
pub(super) struct ListSource {
    rows: std::vec::IntoIter<Option<RawHit>>,
    batch: usize,
    /// How long each batch takes, to let a deadline pass in the middle of a reading.
    pause: std::time::Duration,
    /// How many batches were asked for.
    pub batches: usize,
}

#[cfg(test)]
impl ListSource {
    pub fn new(rows: Vec<Option<RawHit>>) -> Self {
        Self { rows: rows.into_iter(), batch: 32, pause: std::time::Duration::ZERO, batches: 0 }
    }

    pub fn slow(mut self, pause: std::time::Duration) -> Self {
        self.pause = pause;
        self
    }
}

#[cfg(test)]
impl RowSource for ListSource {
    fn next_batch(&mut self) -> Result<Vec<Option<RawHit>>, Error> {
        self.batches += 1;
        std::thread::sleep(self.pause);
        Ok(self.rows.by_ref().take(self.batch).collect())
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;
    use std::time::Duration;

    use super::*;

    fn good(i: usize) -> Option<RawHit> {
        Some(RawHit { name: format!("plan {i}.txt"), path: format!(r"C:\Users\someone\Documents\plan {i}.txt"), attributes: 0x20, modified: None })
    }

    fn noise(i: usize) -> Option<RawHit> {
        Some(RawHit {
            name: format!("plan {i}.js"),
            path: format!(r"C:\Users\someone\project\node_modules\pkg{i}\plan {i}.js"),
            attributes: 0x20,
            modified: None,
        })
    }

    fn limits(want: usize, cap: usize) -> Limits {
        Limits { deadline: Instant::now() + Duration::from_secs(60), want, cap }
    }

    fn never() -> bool {
        false
    }

    #[test]
    fn noise_at_the_head_is_set_aside_and_the_rows_behind_it_are_found() {
        let rows: Vec<_> = (0..3500).map(noise).chain((0..10).map(good)).collect();
        let mut source = ListSource::new(rows);
        let got = read(&mut source, &limits(48, 20_000), &never).expect("read");
        assert_eq!(got.rows.len(), 10);
        assert_eq!(got.seen, 3510);
        assert_eq!(got.end, ReadEnd::Exhausted);
    }

    #[test]
    fn enough_rows_end_the_reading_and_noise_does_not_count_toward_enough() {
        let rows: Vec<_> = (0..1000).map(noise).chain((0..500).map(good)).collect();
        let mut source = ListSource::new(rows);
        let got = read(&mut source, &limits(100, 20_000), &never).expect("read");
        assert_eq!(got.end, ReadEnd::Enough);
        // The batch in hand is finished, so a few more than wanted may be kept.
        assert!((100..132).contains(&got.rows.len()), "{}", got.rows.len());
        assert!(got.seen >= 1100);
    }

    #[test]
    fn reaching_the_cap_is_told_apart_from_running_out_of_rows() {
        // All noise, more of it than the cap allows.
        let mut source = ListSource::new((0..500).map(noise).collect());
        let got = read(&mut source, &limits(10, 100), &never).expect("read");
        assert_eq!(got.end, ReadEnd::Capped);
        assert_eq!(got.seen, 100);
        assert!(got.rows.is_empty());
        // The same rows with room to spare run out instead.
        let mut source = ListSource::new((0..500).map(noise).collect());
        let got = read(&mut source, &limits(10, 1000), &never).expect("read");
        assert_eq!(got.end, ReadEnd::Exhausted);
        assert_eq!(got.seen, 500);
    }

    #[test]
    fn rows_that_could_not_be_read_count_toward_the_cap_but_are_not_kept() {
        let rows: Vec<_> = (0..64).map(|_| None).chain((0..3).map(good)).collect();
        let mut source = ListSource::new(rows);
        let got = read(&mut source, &limits(10, 20_000), &never).expect("read");
        assert_eq!(got.rows.len(), 3);
        assert_eq!(got.seen, 67);
        assert_eq!(got.end, ReadEnd::Exhausted);
    }

    #[test]
    fn a_deadline_that_has_passed_reads_nothing() {
        let mut source = ListSource::new((0..100).map(good).collect());
        let late = Limits { deadline: Instant::now(), want: 10, cap: 1000 };
        let got = read(&mut source, &late, &never).expect("read");
        assert_eq!(got.end, ReadEnd::Deadline);
        assert!(got.rows.is_empty());
        assert_eq!(source.batches, 0);
    }

    #[test]
    fn a_deadline_that_passes_in_the_middle_ends_the_reading_there() {
        // 40 batches of 20 ms each would take 800 ms; the deadline is at 100 ms.
        let mut source = ListSource::new((0..1280).map(noise).collect()).slow(Duration::from_millis(20));
        let soon = Limits { deadline: Instant::now() + Duration::from_millis(100), want: 10, cap: 20_000 };
        let got = read(&mut source, &soon, &never).expect("read");
        assert_eq!(got.end, ReadEnd::Deadline);
        assert!(got.seen < 1280, "{}", got.seen);
    }

    #[test]
    fn a_newer_search_taking_over_stops_the_reading() {
        let asked = Cell::new(0);
        let stop = || {
            asked.set(asked.get() + 1);
            asked.get() > 3
        };
        let mut source = ListSource::new((0..1000).map(noise).collect());
        let got = read(&mut source, &limits(10, 20_000), &stop).expect("read");
        assert_eq!(got.end, ReadEnd::Stopped);
        // Three batches were read before the fourth look at the flag.
        assert_eq!(got.seen, 96);
    }

    #[test]
    fn an_empty_source_is_exhausted_at_once() {
        let mut source = ListSource::new(Vec::new());
        let got = read(&mut source, &limits(10, 100), &never).expect("read");
        assert_eq!((got.rows.len(), got.seen, got.end), (0, 0, ReadEnd::Exhausted));
    }

    struct Failing;

    impl RowSource for Failing {
        fn next_batch(&mut self) -> Result<Vec<Option<RawHit>>, Error> {
            Err(Error::from(windows::Win32::Foundation::E_FAIL))
        }
    }

    #[test]
    fn a_failure_of_the_source_is_passed_on() {
        assert!(read(&mut Failing, &limits(10, 100), &never).is_err());
    }
}
