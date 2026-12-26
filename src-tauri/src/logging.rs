//! A small log: to the console in development builds, and to a file that is started afresh once
//! it grows large.
//!
//! Until this copy has claimed the right to run, it only ever appends: a second launch must not
//! move the file out from under the copy that is running (Windows lets a file that is open for
//! writing be renamed, and the first copy would then go on writing to the old name). Once the
//! claim is won, [`own`] makes this copy the owner, and the owner rotates the file whenever it
//! passes the limit, at start and while running.

use std::fs::{self, File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use log::{LevelFilter, Log, Metadata, Record};
use wowos_shell::settings;

const MAX_BYTES: u64 = 1_000_000;
/// How soon a log that could not be opened is tried again. Not on every line: a file that stays
/// unopenable would then cost a system call per line.
const REOPEN_AFTER: Duration = Duration::from_secs(1);
/// What the file is renamed to when it is started afresh. An older one of that name is replaced.
const PREVIOUS: &str = "wowos.previous.log";

/// The log file, and how much has been written to it.
struct Sink {
    file: Option<File>,
    /// Held as an `Option` so that a `static` can start with none.
    path: Option<PathBuf>,
    /// The size of the file as far as this copy knows: its length when opened, plus what it wrote.
    written: u64,
    limit: u64,
    /// Only the copy that holds the instance claim may rotate.
    owner: bool,
    /// When a file that is not open may be tried again: not before this.
    reopen_at: Option<Instant>,
}

impl Sink {
    const fn closed() -> Sink {
        Sink { file: None, path: None, written: 0, limit: MAX_BYTES, owner: false, reopen_at: None }
    }

    /// Opens `path` for appending. If it cannot be opened nothing is logged to a file, and
    /// nothing else goes wrong.
    fn open(path: PathBuf, limit: u64) -> Sink {
        let file = OpenOptions::new().create(true).append(true).open(&path).ok();
        let written = file.as_ref().and_then(|f| f.metadata().ok()).map_or(0, |m| m.len());
        Sink { file, path: Some(path), written, limit, owner: false, reopen_at: None }
    }

    fn write(&mut self, line: &str) {
        self.write_at(line, Instant::now());
    }

    /// Writes one line. A file that is not open (it could not be opened, or reopened after a
    /// rotation: a scanner holding the name for a moment, a folder that was not there) is tried
    /// again, at most once a second, so that one failure does not silence the log for the rest of
    /// the run, which is when it is wanted most. Lines that come while it is closed are lost.
    fn write_at(&mut self, line: &str, now: Instant) {
        if self.file.is_none() {
            self.reopen(now);
        }
        if let Some(file) = self.file.as_mut()
            && file.write_all(line.as_bytes()).is_ok()
        {
            self.written += line.len() as u64;
        }
        if self.owner && self.written > self.limit {
            self.rotate(now);
        }
    }

    /// Tries to open the file again if the wait since the last failure is over.
    fn reopen(&mut self, now: Instant) {
        let Some(path) = self.path.as_ref() else {
            return;
        };
        if self.reopen_at.is_some_and(|at| now < at) {
            return;
        }
        match OpenOptions::new().create(true).append(true).open(path) {
            Ok(file) => {
                self.written = file.metadata().map_or(0, |m| m.len());
                self.file = Some(file);
                self.reopen_at = None;
            }
            Err(_) => self.reopen_at = Some(now.checked_add(REOPEN_AFTER).unwrap_or(now)),
        }
    }

    /// Becomes the owner, and starts the file afresh if an earlier run left it over the limit.
    fn own(&mut self) {
        self.owner = true;
        if self.written > self.limit {
            self.rotate(Instant::now());
        }
    }

    /// Moves the file to [`PREVIOUS`] and carries on in an empty one. If something else holds
    /// the file so that it cannot be moved, carries on in the same one and tries again only after
    /// another `limit` bytes, not on every line.
    fn rotate(&mut self, now: Instant) {
        let Some(path) = self.path.clone() else {
            return;
        };
        // Our own handle first: a file that is open cannot be replaced on every file system.
        self.file = None;
        if let Err(error) = fs::rename(&path, path.with_file_name(PREVIOUS)) {
            // Logging from inside the logger would deadlock on its own mutex; the console has it.
            if cfg!(debug_assertions) {
                eprintln!("the log could not be started afresh: {error}");
            }
        }
        self.reopen_at = None;
        // If this fails the file stays closed and `write_at` tries again, a second later and then
        // every second, instead of leaving the log silent for good.
        self.reopen(now);
        // Whatever the file holds now, the count starts again: after a rotation it is empty, and
        // after a rename that failed this is what makes the next try come after another `limit`
        // bytes, not on the very next line.
        self.written = 0;
    }
}

struct Logger {
    sink: Mutex<Sink>,
}

static LOGGER: Logger = Logger { sink: Mutex::new(Sink::closed()) };

impl Log for Logger {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let line = format!("{seconds} {:5} {}: {}\n", record.level(), record.target(), record.args());
        if cfg!(debug_assertions) {
            eprint!("{line}");
        }
        if let Ok(mut sink) = self.sink.lock() {
            sink.write(&line);
        }
    }

    fn flush(&self) {}
}

/// Opens the log and installs it. Only appends: see the top of this file.
pub fn start() {
    let folder = settings::local_dir().join("logs");
    let _ = fs::create_dir_all(&folder);
    if let Ok(mut sink) = LOGGER.sink.lock() {
        *sink = Sink::open(folder.join("wowos.log"), MAX_BYTES);
    }
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(if cfg!(debug_assertions) { LevelFilter::Debug } else { LevelFilter::Info });
    }
    std::panic::set_hook(Box::new(|info| log::error!("panic: {info}")));
}

/// Called once this copy has won the right to run. From now on it keeps the log from growing
/// without end, and starts it afresh now if an earlier run left it large.
pub fn own() {
    if let Ok(mut sink) = LOGGER.sink.lock() {
        sink.own();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU32, Ordering};

    /// A fresh folder under the system's temporary one, removed when dropped.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new() -> Scratch {
            static COUNT: AtomicU32 = AtomicU32::new(0);
            let folder = std::env::temp_dir().join(format!("wowos-log-test-{}-{}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed)));
            let _ = fs::remove_dir_all(&folder);
            fs::create_dir_all(&folder).expect("a scratch folder");
            Scratch(folder)
        }

        fn log(&self) -> PathBuf {
            self.0.join("wowos.log")
        }

        fn previous(&self) -> PathBuf {
            self.0.join(PREVIOUS)
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn text(path: &PathBuf) -> String {
        fs::read_to_string(path).unwrap_or_default()
    }

    #[test]
    fn a_copy_that_does_not_own_the_log_only_appends() {
        let scratch = Scratch::new();
        fs::write(scratch.log(), "x".repeat(200)).unwrap();
        let mut sink = Sink::open(scratch.log(), 100);
        // Over the limit already, but not the owner: nothing is moved.
        sink.write("second launch\n");
        sink.write("again\n");
        assert!(!scratch.previous().exists());
        assert!(text(&scratch.log()).ends_with("second launch\nagain\n"));
        assert_eq!(text(&scratch.log()).len(), 200 + 14 + 6);
    }

    #[test]
    fn the_owner_starts_an_oversized_file_afresh_at_once() {
        let scratch = Scratch::new();
        fs::write(scratch.log(), "old line\n".repeat(30)).unwrap();
        let mut sink = Sink::open(scratch.log(), 100);
        sink.own();
        assert_eq!(text(&scratch.previous()), "old line\n".repeat(30));
        assert_eq!(text(&scratch.log()), "");
        sink.write("new line\n");
        assert_eq!(text(&scratch.log()), "new line\n");
        // A small file is left alone.
        let mut small = Sink::open(scratch.log(), 100);
        small.own();
        assert_eq!(text(&scratch.log()), "new line\n");
    }

    #[test]
    fn the_owner_rotates_while_running_and_replaces_an_older_previous() {
        let scratch = Scratch::new();
        fs::write(scratch.previous(), "from long ago\n").unwrap();
        let mut sink = Sink::open(scratch.log(), 50);
        sink.own();
        for n in 0..10 {
            sink.write(&format!("line number {n}\n"));
        }
        // 14 bytes a line: the fourth line passes 50, so the file was started afresh after it,
        // and again after the eighth.
        let previous = text(&scratch.previous());
        let current = text(&scratch.log());
        assert!(!previous.contains("from long ago"), "the older file was replaced");
        assert!(previous.contains("line number 7") && !previous.contains("line number 8"), "{previous}");
        assert!(current.contains("line number 9") && !current.contains("line number 7"), "{current}");
        assert!(current.len() <= 50 + 14);
    }

    #[test]
    fn a_rotation_that_cannot_move_the_file_goes_on_in_it_and_waits() {
        let scratch = Scratch::new();
        // A folder where the previous log should go: the rename must fail.
        fs::create_dir(scratch.previous()).unwrap();
        let mut sink = Sink::open(scratch.log(), 40);
        sink.own();
        for n in 0..8 {
            sink.write(&format!("line number {n}\n"));
        }
        let all = text(&scratch.log());
        // Nothing was lost or doubled, and the count was reset so that the retry is not on every line.
        assert!(all.contains("line number 0") && all.contains("line number 7"), "{all}");
        assert!(sink.written <= 40 + 14);
    }

    #[test]
    fn the_count_starts_at_the_length_of_the_file() {
        let scratch = Scratch::new();
        fs::write(scratch.log(), "12345").unwrap();
        let mut sink = Sink::open(scratch.log(), 1000);
        assert_eq!(sink.written, 5);
        sink.write("678\n");
        assert_eq!(sink.written, 9);
    }

    #[test]
    fn a_log_that_cannot_be_opened_is_not_an_error() {
        let scratch = Scratch::new();
        // The path is a folder, so opening it for writing fails.
        let mut sink = Sink::open(scratch.0.clone(), 10);
        sink.own();
        sink.write("nobody hears this\n");
        assert!(sink.file.is_none());
    }

    #[test]
    fn a_log_that_could_not_be_opened_is_tried_again_after_a_second_and_not_on_every_line() {
        let scratch = Scratch::new();
        let folder = scratch.0.join("later");
        let log = folder.join("wowos.log");
        // The folder is not there yet, as it may not be when something else holds the name.
        let mut sink = Sink::open(log.clone(), 100);
        assert!(sink.file.is_none());
        let t0 = Instant::now();
        sink.write_at("lost one\n", t0);
        fs::create_dir_all(&folder).unwrap();
        sink.write_at("lost two\n", t0 + Duration::from_millis(500));
        assert!(sink.file.is_none(), "not tried again within the second");
        sink.write_at("kept\n", t0 + Duration::from_millis(1100));
        assert_eq!(text(&log), "kept\n");
        assert_eq!(sink.written, 5);
        // Open again, it is written to without further ado.
        sink.write_at("also kept\n", t0 + Duration::from_millis(1101));
        assert_eq!(text(&log), "kept\nalso kept\n");
    }

    #[test]
    fn a_file_that_cannot_be_opened_for_good_costs_one_try_a_second_and_nothing_else() {
        let scratch = Scratch::new();
        // A folder where the file should be: opening it for writing fails every time.
        let mut sink = Sink::open(scratch.0.clone(), 10);
        let t0 = Instant::now();
        for n in 0..10u64 {
            sink.write_at("nobody hears this\n", t0 + Duration::from_millis(n * 50));
        }
        assert!(sink.file.is_none());
        assert_eq!(sink.written, 0);
        assert_eq!(sink.reopen_at, Some(t0 + REOPEN_AFTER), "one try at the start, the next due a second after it");
    }

    #[test]
    fn a_reopened_file_counts_from_what_it_already_holds() {
        let scratch = Scratch::new();
        fs::write(scratch.log(), "12345").unwrap();
        let mut sink = Sink { path: Some(scratch.log()), limit: 1000, ..Sink::closed() };
        sink.write_at("678\n", Instant::now());
        assert_eq!(sink.written, 9);
        assert_eq!(text(&scratch.log()), "12345678\n");
    }
}
