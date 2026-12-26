//! The guard: a program that waits for the shell to end and puts the taskbar back if the shell
//! did not. Why it is a program of its own, and why it runs in two steps, is explained in
//! `wowos_shell::guard`.
//!
//! ```text
//! wowos-guard.exe <pid>            started by the shell: starts the next line, and ends
//! wowos-guard.exe <pid> --watch    waits for process <pid> to end, then tidies up after it
//! ```

// No console window, in any kind of build: this program is never something to look at.
#![windows_subsystem = "windows"]

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::time::{SystemTime, UNIX_EPOCH};

use log::{LevelFilter, Log, Metadata, Record};
use wowos_shell::taskbar::Outcome;
use wowos_shell::{guard, settings};

/// Writes to the shell's own log file, in the shell's format. It opens the file for each line:
/// the guard says something a handful of times in its life, and the shell may start the file
/// afresh in between.
struct Logger;

impl Log for Logger {
    fn enabled(&self, _: &Metadata) -> bool {
        true
    }

    fn log(&self, record: &Record) {
        let folder = settings::local_dir().join("logs");
        let _ = fs::create_dir_all(&folder);
        if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(folder.join("wowos.log")) {
            let seconds = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            let _ = writeln!(file, "{seconds} {:5} {}: {}", record.level(), record.target(), record.args());
        }
    }

    fn flush(&self) {}
}

static LOGGER: Logger = Logger;

fn main() {
    // As the shell does, and for the same reason: see `settings::adopt_earlier_variables`.
    settings::adopt_earlier_variables();
    if log::set_logger(&LOGGER).is_ok() {
        log::set_max_level(LevelFilter::Info);
    }
    let mut args = std::env::args().skip(1);
    let Some(pid) = args.next().and_then(|text| text.parse::<u32>().ok()) else {
        return;
    };
    if args.next().as_deref() == Some(guard::WATCH) {
        let outcome = guard::watch(pid);
        if outcome != Outcome::Nothing {
            log::warn!("the shell ended without tidying up; taskbar {outcome:?}");
        }
    } else {
        match std::env::current_exe() {
            Ok(exe) if guard::launch(&exe, pid) => {}
            _ => log::warn!("cannot start watching process {pid}"),
        }
    }
}
