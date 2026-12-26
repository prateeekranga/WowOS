//! How busy the processor is and how much memory is in use, for the readings in the Control Hub.
//!
//! They are read only while the hub shows them (`status::Command::WatchLoad`), once a second and on the status thread. With the hub closed
//! no meter exists and nothing is read: all that stays is a pair of counters for `--report`.

use std::mem::size_of;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::Win32::Foundation::FILETIME;
use windows::Win32::System::Threading::GetSystemTimes;
use windows::core::BOOL;

/// One reading, in whole percent and, for the memory, also in gigabytes with one decimal. Values that do not move are not sent again,
/// which is why they are rounded here and not on the page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
pub struct Load {
    /// The share of the processor's time that was not idle since the reading before, 0 to 100. None for the first reading, which has
    /// nothing to compare with.
    pub processor: Option<u8>,
    /// The share of memory that is in use, 0 to 100.
    pub memory: u8,
    /// Memory in use and memory in all, in gigabytes with one decimal. Whole `f64`s that were rounded, because the state reaches the pages
    /// as JSON values, which have no `f32`: a 15.8 widened from one would be sent as 15.800000190734863.
    pub used: f64,
    pub total: f64,
}

// What `--report` says ------------------------------------------------------------------------------

/// Whether a meter exists and how many looks at the computer all meters have taken, so that a person can see that the readings go on while
/// the hub is open (one more every second) and stop when it is closed.
#[derive(Debug)]
pub(crate) struct Counts {
    meters: AtomicUsize,
    reads: AtomicU64,
}

impl Counts {
    pub(crate) const fn new() -> Counts {
        Counts { meters: AtomicUsize::new(0), reads: AtomicU64::new(0) }
    }

    fn line(&self) -> String {
        let watched = if self.meters.load(Ordering::Relaxed) > 0 { "yes" } else { "no" };
        format!("load watched={watched} reads={}", self.reads.load(Ordering::Relaxed))
    }

    #[cfg(test)]
    pub(crate) fn meters(&self) -> usize {
        self.meters.load(Ordering::Relaxed)
    }

    #[cfg(test)]
    pub(crate) fn reads(&self) -> u64 {
        self.reads.load(Ordering::Relaxed)
    }
}

static COUNTS: Counts = Counts::new();

/// The line of `--report`, `load watched=<yes|no> reads=<n>`: no names, only counts.
pub fn line() -> String {
    COUNTS.line()
}

// The processor ---------------------------------------------------------------------------------

/// The time that all processors together have spent idle, in kernel mode (which contains the idle time) and in user mode, as Windows
/// counts it since the computer started, in units of 100 nanoseconds. On a computer with more than 64 processors Windows adds up only
/// those of the group that the calling thread is in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Times {
    idle: u64,
    kernel: u64,
    user: u64,
}

/// Two looks that give a share are at least this far apart. Windows moves these counters in steps of its clock tick, so a share taken over
/// less would jump about between looks.
const MIN_GAP: Duration = Duration::from_secs(1);

/// The share of the processor that was busy between two looks, kept from look to look.
#[derive(Debug, Default)]
struct Processor {
    /// When the look was taken that the next one is measured from, and what it said.
    last: Option<(Instant, Times)>,
    /// What the last two looks that were far enough apart gave.
    share: Option<u8>,
}

impl Processor {
    /// Takes a look and gives the share of the time since the look before that was not idle, in whole percent from 0 to 100.
    ///
    /// None until there are two looks a second apart. A look that comes too soon changes nothing and gives what was known. Counters that
    /// stand still give what was known as well, and the look they were compared with stays the one to compare with. Counters or a clock
    /// that went back (a wrapped counter, a changed processor group) would give a negative share: that look starts again instead, and
    /// the share is none until the next one.
    fn look(&mut self, at: Instant, now: Times) -> Option<u8> {
        let Some((then, before)) = self.last else {
            return self.start_again(at, now);
        };
        if at < then {
            return self.start_again(at, now);
        }
        if at.duration_since(then) < MIN_GAP {
            return self.share;
        }
        let (Some(idle), Some(kernel), Some(user)) =
            (now.idle.checked_sub(before.idle), now.kernel.checked_sub(before.kernel), now.user.checked_sub(before.user))
        else {
            return self.start_again(at, now);
        };
        // Kernel time contains the idle time, so the time that passed is kernel and user together.
        let all = kernel.saturating_add(user);
        if all == 0 {
            return self.share;
        }
        let busy = all - idle.min(all);
        // Rounded to the nearest, in a width that cannot overflow.
        let percent = (u128::from(busy) * 100 + u128::from(all) / 2) / u128::from(all);
        self.last = Some((at, now));
        self.share = Some(percent.min(100) as u8);
        self.share
    }

    fn start_again(&mut self, at: Instant, now: Times) -> Option<u8> {
        self.last = Some((at, now));
        self.share = None;
        None
    }
}

fn system_times() -> Option<Times> {
    let (mut idle, mut kernel, mut user) = (FILETIME::default(), FILETIME::default(), FILETIME::default());
    // SAFETY: three structures that live for the whole call, which fills them in.
    unsafe { GetSystemTimes(Some(&raw mut idle), Some(&raw mut kernel), Some(&raw mut user)) }.ok()?;
    let ticks = |time: FILETIME| (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime);
    Some(Times { idle: ticks(idle), kernel: ticks(kernel), user: ticks(user) })
}

// The memory ------------------------------------------------------------------------------------

/// `MEMORYSTATUSEX`, declared here because the part of the `windows` crate that holds it is not one of the enabled ones. Of the fields
/// that Windows fills in only the first four are used; the others are there for the size, which is what Windows checks.
#[repr(C)]
#[derive(Debug, Default)]
struct MemoryStatus {
    length: u32,
    /// `dwMemoryLoad`: the share of physical memory in use, in whole percent.
    percent: u32,
    /// `ullTotalPhys` and `ullAvailPhys`, in bytes.
    total: u64,
    available: u64,
    /// The page file, the address space and the extended memory of it.
    _rest: [u64; 5],
}

fn memory_status() -> Option<MemoryStatus> {
    windows::core::link!("kernel32.dll" "system" fn GlobalMemoryStatusEx(buffer: *mut MemoryStatus) -> BOOL);
    let mut status = MemoryStatus { length: size_of::<MemoryStatus>() as u32, ..MemoryStatus::default() };
    // SAFETY: the structure is the one the call fills, and its length is set first, as the call wants.
    unsafe { GlobalMemoryStatusEx(&mut status) }.as_bool().then_some(status)
}

const GIGABYTE: f64 = 1_073_741_824.0;

/// Bytes in gigabytes of 2^30, which is what Task Manager calls GB, rounded to one decimal.
fn gigabytes(bytes: u64) -> f64 {
    (bytes as f64 / GIGABYTE * 10.0).round() / 10.0
}

/// What the memory part of a reading says: in use is all there is less what is available, as Task Manager counts it. None for a
/// computer that says it has no memory, which is not something to show.
fn memory_load(status: &MemoryStatus) -> Option<Load> {
    (status.total > 0).then(|| Load {
        processor: None,
        memory: status.percent.min(100) as u8,
        used: gigabytes(status.total.saturating_sub(status.available)),
        total: gigabytes(status.total),
    })
}

// The meter -------------------------------------------------------------------------------------

/// Takes the readings. The processor's share is the difference between two looks, so a meter is kept for as long as the hub is
/// watched and dropped when it is not.
#[derive(Debug)]
pub struct Meter {
    processor: Processor,
    /// Windows did not answer once. It is not asked again by this meter: a call that fails will go on failing, and the readings stay empty.
    refused: bool,
    counts: &'static Counts,
}

impl Meter {
    pub fn new() -> Meter {
        Meter::counting(&COUNTS)
    }

    /// A meter that counts in `counts`, which a test has for itself, so that tests that run side by side do not count each other's looks.
    pub(crate) fn counting(counts: &'static Counts) -> Meter {
        counts.meters.fetch_add(1, Ordering::Relaxed);
        Meter { processor: Processor::default(), refused: false, counts }
    }

    /// One look at the computer: the processor's share since the look before (none for the first, and for a look that comes less than
    /// a second after the one before it, which gives what that one said), and the memory. None when Windows does not say, and for ever
    /// after that for this meter.
    pub fn read(&mut self) -> Option<Load> {
        self.read_by(look_at_the_computer)
    }

    fn read_by(&mut self, look: impl FnOnce(&mut Processor) -> Option<Load>) -> Option<Load> {
        if self.refused {
            return None;
        }
        self.counts.reads.fetch_add(1, Ordering::Relaxed);
        let load = look(&mut self.processor);
        if load.is_none() {
            log::warn!("load: Windows does not say how hard the computer works; the readings stay empty");
            self.refused = true;
        }
        load
    }
}

impl Default for Meter {
    fn default() -> Meter {
        Meter::new()
    }
}

impl Drop for Meter {
    fn drop(&mut self) {
        self.counts.meters.fetch_sub(1, Ordering::Relaxed);
    }
}

fn look_at_the_computer(processor: &mut Processor) -> Option<Load> {
    let at = Instant::now();
    let times = system_times()?;
    let memory = memory_load(&memory_status()?)?;
    Some(Load { processor: processor.look(at, times), ..memory })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn times(idle: u64, kernel: u64, user: u64) -> Times {
        Times { idle, kernel, user }
    }

    fn after(start: Instant, millis: u64) -> Instant {
        start + Duration::from_millis(millis)
    }

    #[test]
    fn a_reading_is_sent_with_the_names_of_the_interface_and_a_first_one_has_no_processor() {
        let first = Load { processor: None, memory: 41, used: 6.5, total: 15.8 };
        assert_eq!(serde_json::to_value(first).unwrap(), serde_json::json!({ "processor": null, "memory": 41, "used": 6.5, "total": 15.8 }));
        let later = Load { processor: Some(7), ..first };
        assert_eq!(serde_json::to_value(later).unwrap()["processor"], 7);
    }

    #[test]
    fn the_first_look_has_nothing_to_compare_with() {
        let mut processor = Processor::default();
        assert_eq!(processor.look(Instant::now(), times(5_000, 9_000, 3_000)), None);
    }

    #[test]
    fn a_second_look_gives_the_busy_part_of_the_time_between_the_two() {
        let start = Instant::now();
        // Not the time since the computer started: that would say 37 here, from 10,750 idle of 17,000.
        let mut processor = Processor::default();
        processor.look(start, times(10_000, 12_000, 4_000));
        // Kernel time contains idle time: of 1,000 ticks that passed, 750 were idle, so a quarter was busy.
        assert_eq!(processor.look(after(start, 1_000), times(10_750, 13_000, 4_000)), Some(25));
        // User time is time that was busy, and counts as passed time of its own: 500 idle of 800 + 200.
        assert_eq!(processor.look(after(start, 2_000), times(11_250, 13_800, 4_200)), Some(50));
    }

    #[test]
    fn all_busy_is_a_hundred_and_all_idle_is_nothing() {
        let start = Instant::now();
        let mut processor = Processor::default();
        processor.look(start, times(0, 0, 0));
        assert_eq!(processor.look(after(start, 1_000), times(0, 400, 600)), Some(100));
        assert_eq!(processor.look(after(start, 2_000), times(1_000, 1_400, 600)), Some(0));
    }

    #[test]
    fn the_share_is_rounded_to_the_nearest_whole_percent() {
        let share = |idle: u64, all: u64| {
            let start = Instant::now();
            let mut processor = Processor::default();
            processor.look(start, times(0, 0, 0));
            processor.look(after(start, 1_000), times(idle, all, 0))
        };
        assert_eq!(share(2, 3), Some(33));
        assert_eq!(share(1, 3), Some(67));
        assert_eq!(share(199, 200), Some(1), "half a percent goes up");
        assert_eq!(share(200, 201), Some(0));
    }

    #[test]
    fn a_look_that_comes_too_soon_gives_what_was_known_and_changes_nothing() {
        let start = Instant::now();
        let mut processor = Processor::default();
        assert_eq!(processor.look(start, times(0, 0, 0)), None);
        assert_eq!(processor.look(after(start, 400), times(100, 200, 0)), None, "nothing is known yet");
        assert_eq!(processor.look(after(start, 999), times(499, 999, 0)), None, "a millisecond short");
        // A second after the FIRST look, and not after the one that was too soon.
        assert_eq!(processor.look(after(start, 1_000), times(500, 1_000, 0)), Some(50));
        assert_eq!(processor.look(after(start, 1_300), times(500, 1_100, 0)), Some(50), "what was known");
        // From the look at one second and not from the one at 1.3: 100 of 1,000 idle, where from 1.3 it would be 100 of 900.
        assert_eq!(processor.look(after(start, 2_000), times(600, 2_000, 0)), Some(90));
    }

    #[test]
    fn time_that_stands_still_gives_what_was_known_and_is_compared_again_later() {
        let start = Instant::now();
        let mut processor = Processor::default();
        processor.look(start, times(0, 0, 0));
        assert_eq!(processor.look(after(start, 1_000), times(500, 1_000, 0)), Some(50));
        assert_eq!(processor.look(after(start, 2_000), times(500, 1_000, 0)), Some(50), "the counters did not move");
        // Compared with the look at one second, which is still the one to compare with: half a second after the one that saw nothing
        // would be too soon.
        assert_eq!(processor.look(after(start, 2_500), times(600, 2_000, 0)), Some(90));

        let mut never = Processor::default();
        never.look(start, times(7, 7, 7));
        assert_eq!(never.look(after(start, 1_000), times(7, 7, 7)), None, "still nothing to say");
        assert_eq!(never.look(after(start, 2_000), times(7, 507, 7)), Some(100));
    }

    #[test]
    fn counters_or_clocks_that_go_back_never_give_a_negative_share() {
        let start = Instant::now();
        let mut processor = Processor::default();
        processor.look(start, times(5_000, 9_000, 3_000));
        assert_eq!(processor.look(after(start, 1_000), times(5_500, 9_500, 3_000)), Some(0));
        // All three went back: this look starts again, and the share known before is not kept.
        assert_eq!(processor.look(after(start, 2_000), times(4_000, 8_000, 2_500)), None);
        assert_eq!(processor.look(after(start, 2_400), times(4_200, 8_200, 2_500)), None, "too soon, and what was known is gone");
        assert_eq!(processor.look(after(start, 3_000), times(4_500, 8_500, 2_500)), Some(0), "compared with the look that started again");
        // Each of the three alone, with the other two moving on.
        for back in 0..3 {
            let mut alone = Processor::default();
            alone.look(start, times(5_000, 9_000, 3_000));
            let mut now = [5_500, 9_500, 3_500];
            now[back] -= 1_000;
            assert_eq!(alone.look(after(start, 1_000), times(now[0], now[1], now[2])), None, "counter {back} went back");
        }
        // A counter that wrapped round.
        let mut wrapped = Processor::default();
        wrapped.look(start, times(u64::MAX - 10, u64::MAX - 5, 0));
        assert_eq!(wrapped.look(after(start, 1_000), times(20, 40, 0)), None);
        assert_eq!(wrapped.look(after(start, 2_000), times(30, 140, 0)), Some(90));
    }

    #[test]
    fn a_clock_that_goes_back_starts_again() {
        let start = Instant::now();
        let mut processor = Processor::default();
        processor.look(after(start, 10_000), times(0, 0, 0));
        assert_eq!(processor.look(after(start, 11_000), times(500, 1_000, 0)), Some(50));
        assert_eq!(processor.look(after(start, 5_000), times(900, 2_000, 0)), None, "five seconds before the look before");
        assert_eq!(processor.look(after(start, 6_000), times(1_400, 3_000, 0)), Some(50));
    }

    #[test]
    fn more_idle_time_than_time_is_nothing_busy_and_huge_counts_do_not_overflow() {
        let start = Instant::now();
        let mut processor = Processor::default();
        processor.look(start, times(0, 0, 0));
        assert_eq!(processor.look(after(start, 1_000), times(900, 500, 0)), Some(0));

        let mut huge = Processor::default();
        huge.look(start, times(0, 0, 0));
        assert_eq!(huge.look(after(start, 1_000), times(0, u64::MAX, u64::MAX)), Some(100));
    }

    #[test]
    fn the_structure_of_the_memory_call_is_the_size_windows_asks_for() {
        // MEMORYSTATUSEX: two 32-bit numbers and seven 64-bit ones, in this order. Windows refuses a length that is not its own.
        assert_eq!(size_of::<MemoryStatus>(), 64);
        assert_eq!(std::mem::offset_of!(MemoryStatus, length), 0);
        assert_eq!(std::mem::offset_of!(MemoryStatus, percent), 4);
        assert_eq!(std::mem::offset_of!(MemoryStatus, total), 8);
        assert_eq!(std::mem::offset_of!(MemoryStatus, available), 16);
    }

    #[test]
    fn memory_is_counted_in_gigabytes_of_two_to_the_thirtieth_and_what_is_in_use_is_what_is_not_available() {
        let bytes = |gb: f64| (gb * GIGABYTE) as u64;
        let status = MemoryStatus { percent: 41, total: bytes(15.83), available: bytes(15.83 - 6.52), ..MemoryStatus::default() };
        assert_eq!(memory_load(&status), Some(Load { processor: None, memory: 41, used: 6.5, total: 15.8 }));
        // 16 GB of installed memory with 6.4 of them in use.
        let sixteen = MemoryStatus { percent: 40, total: 16 << 30, available: bytes(9.6), ..MemoryStatus::default() };
        assert_eq!(memory_load(&sixteen).map(|load| (load.used, load.total)), Some((6.4, 16.0)));
    }

    #[test]
    fn memory_that_cannot_be_true_is_cut_to_what_can() {
        let nothing = MemoryStatus { percent: 12, total: 0, available: 0, ..MemoryStatus::default() };
        assert_eq!(memory_load(&nothing), None, "a computer without memory is not a reading");
        // More available than there is; and a percentage over a hundred.
        let odd = MemoryStatus { percent: 250, total: 8 << 30, available: 9 << 30, ..MemoryStatus::default() };
        assert_eq!(memory_load(&odd), Some(Load { processor: None, memory: 100, used: 0.0, total: 8.0 }));
    }

    #[test]
    fn a_reading_that_has_not_moved_is_the_same_reading_and_so_is_not_sent_again() {
        let reading = |used: f64| {
            let total = 16u64 << 30;
            let status = MemoryStatus { percent: 40, total, available: total - (used * GIGABYTE) as u64, ..MemoryStatus::default() };
            memory_load(&status)
        };
        assert_eq!(reading(6.50), reading(6.53), "30 MB is inside the same tenth");
        assert_ne!(reading(6.50), reading(6.60));
        // Rounded here, so that the state is compared on what is shown: a 6.5 that is 6.499999999 would be sent as that.
        assert_eq!(serde_json::to_value(reading(6.53).unwrap()).unwrap()["used"], 6.5);
    }

    #[test]
    fn the_looks_and_the_meters_are_counted_for_the_report_and_a_meter_that_is_gone_is_not_watched() {
        static HERE: Counts = Counts::new();
        assert_eq!(HERE.line(), "load watched=no reads=0");
        let mut meter = Meter::counting(&HERE);
        assert_eq!(HERE.line(), "load watched=yes reads=0");
        meter.read().expect("Windows says how much memory there is");
        meter.read().expect("and again");
        assert_eq!(HERE.line(), "load watched=yes reads=2");
        drop(meter);
        assert_eq!(HERE.line(), "load watched=no reads=2", "the looks stay counted; nobody looks any more");
        assert_eq!((HERE.meters(), HERE.reads()), (0, 2));
    }

    #[test]
    fn a_computer_that_will_not_tell_is_asked_once_and_the_readings_stay_empty() {
        static HERE: Counts = Counts::new();
        let mut meter = Meter::counting(&HERE);
        assert_eq!(meter.read_by(|_| None), None);
        assert_eq!(HERE.reads(), 1);
        for _ in 0..5 {
            assert_eq!(meter.read_by(|_| panic!("asked again")), None);
        }
        assert_eq!(meter.read(), None, "the real look is not taken either");
        assert_eq!(HERE.reads(), 1, "nothing was asked again and again");
    }

    #[test]
    fn the_real_computer_gives_numbers_that_can_be_true() {
        static HERE: Counts = Counts::new();
        let mut meter = Meter::counting(&HERE);
        let first = meter.read().expect("Windows says how hard the computer works");
        assert_eq!(first.processor, None, "one look has nothing to compare with");
        std::thread::sleep(MIN_GAP + Duration::from_millis(100));
        let second = meter.read().expect("and says it again");
        assert!(second.processor.is_some_and(|share| share <= 100), "{second:?}");
        for load in [first, second] {
            assert!(load.memory <= 100, "{load:?}");
            assert!(load.total >= 0.1 && load.used > 0.0 && load.used <= load.total, "{load:?}");
            // The percentage and the two figures come from one call, so they say the same within what rounding takes.
            let by_the_figures = load.used / load.total * 100.0;
            assert!((f64::from(load.memory) - by_the_figures).abs() <= 1.5 + 10.0 / load.total, "{load:?}");
        }
        assert_eq!(HERE.reads(), 2);
    }

    /// For the lead and for whoever changes the readings: what one look costs, what a meter weighs, and six readings as the hub would show them
    /// (to hold beside Task Manager while it runs). Not a test of anything: it prints.
    /// `cargo test -p wowos-shell load::tests::what_a_look_costs -- --ignored --nocapture`
    #[test]
    #[ignore = "measures, and prints"]
    fn what_a_look_costs() {
        const LOOKS: u32 = 2_000;
        let (mut meter, mut slowest) = (Meter::new(), Duration::ZERO);
        let started = Instant::now();
        for _ in 0..LOOKS {
            let one = Instant::now();
            meter.read().expect("Windows says");
            slowest = slowest.max(one.elapsed());
        }
        let average = started.elapsed() / LOOKS;
        println!("one look: {average:?} on average over {LOOKS}, {slowest:?} the slowest; a meter is {} bytes", size_of::<Meter>());
        let each = |call: &dyn Fn()| {
            let started = Instant::now();
            (0..LOOKS).for_each(|_| call());
            started.elapsed() / LOOKS
        };
        let counters = each(&|| {
            std::hint::black_box(system_times());
        });
        let memory = each(&|| {
            std::hint::black_box(memory_status());
        });
        println!("of which {counters:?} for the processor's counters and {memory:?} for the memory");
        // What the hub would show, to hold beside Task Manager while this runs.
        let mut shown = Meter::new();
        for _ in 0..6 {
            println!("{:?}", shown.read().expect("Windows says"));
            std::thread::sleep(MIN_GAP + Duration::from_millis(50));
        }
    }
}
