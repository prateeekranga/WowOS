//! The opener: everything the program hands to Windows to open or show.
//!
//! A document, a folder, a web address, a page of Windows' Settings or a program of the program's own
//! choosing goes through here, and so does "show in folder". Handing something to Windows can wait as
//! long as a server that has gone away or a handler that hangs takes to answer, and puts nothing on
//! the caller's side to say so: so the call is made on a thread of its own (`wowos-open`), which holds a
//! place in a set (`slots.rs`) for as long as it waits. At most three are under way, one for each thing,
//! and one that has not come back after three minutes is given up, so that three that hang cannot refuse
//! every later one.
//!
//! Nothing here touches the file system or Windows on the calling thread: `hand` looks at a set in memory
//! and starts a thread. What is decided (what may be opened, and whether a hit is opened or shown in its
//! folder) is decided by the callers, before; only the call moves.

use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;

use wowos_shell::com::ComGuard;
use wowos_shell::{control, files, places};

pub use crate::slots::Refused;
use crate::slots::Slots;

/// How many calls may be under way at once.
pub const MOST_OPENS: usize = 3;

/// The places of the opener.
static OPENS: Slots = Slots::new("opens", MOST_OPENS);

/// Calls that ended with the item opened or shown, and calls that did not: not there any more, or Windows
/// said no. One that the person ended themselves is in neither. For the report.
static DONE: AtomicU64 = AtomicU64::new(0);
static FAILED: AtomicU64 = AtomicU64::new(0);

/// What to ask Windows to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Job {
    /// Open `target` with what Windows has registered for it, as a double click does. `check` says that
    /// `target` is a file or a folder of the person's: its place is looked at, and for a local one that it
    /// is there. `folder` says that it was found as a folder, and that it must still be one.
    Open { target: String, check: bool, folder: bool },
    /// Show the item at `path` selected in the folder it is in. `check` as above.
    Reveal { path: String, check: bool },
}

impl Job {
    /// An address, a program of the program's own choosing, or a folder of Windows: nothing to look at first.
    pub fn open(target: &str) -> Job {
        Job::Open { target: target.to_owned(), check: false, folder: false }
    }
}

/// How a call ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Handed to Windows, which took it.
    Done,
    /// Shown in its folder: asked for, or in place of an open that had no program to open it.
    Revealed,
    /// A local item that is not there any more (or no longer what it was found as).
    Gone,
    /// The person said no when Windows asked them something first. Nothing went wrong.
    Declined,
    /// Windows said no, with its error number.
    Failed(u32),
}

/// The calls under way, the calls that found no place, the places given up, and the calls that ended
/// well and badly. For the report.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub under_way: usize,
    pub dropped: u64,
    pub abandoned: u64,
    pub done: u64,
    pub failed: u64,
}

pub fn counts() -> Counts {
    Counts {
        under_way: OPENS.under_way(),
        dropped: OPENS.dropped(),
        abandoned: OPENS.abandoned(),
        done: DONE.load(Ordering::Relaxed),
        failed: FAILED.load(Ordering::Relaxed),
    }
}

/// Gives `job` to a thread of its own and returns at once. `key` names the thing (the target in lower
/// case: it is only ever in memory, never in the log) and `what` the words of the dry run's line (see
/// `dry.rs`: a job that is a person's file or folder gets `, place=local` or `, place=network` added,
/// which only the thread can say). `then` is called on that thread with the outcome. A refused call makes
/// no thread and does not call `then`.
pub fn hand(key: &str, job: Job, what: &str, then: impl FnOnce(Outcome) + Send + 'static) -> Result<(), Refused> {
    hand_with(&OPENS, key, job, what, perform, then)
}

/// `hand` with the set and the work given, so that a test has its own.
fn hand_with(
    slots: &'static Slots,
    key: &str,
    job: Job,
    what: &str,
    work: impl FnOnce(Job, &str) -> Outcome + Send + 'static,
    then: impl FnOnce(Outcome) + Send + 'static,
) -> Result<(), Refused> {
    let place = slots.take(&key.to_lowercase())?;
    let what = what.to_owned();
    let spawned = thread::Builder::new().name("wowos-open".into()).spawn(move || {
        // Given back when this ends, whichever way: after `then`, which only passes the answer on.
        let _place = place;
        let outcome = work(job, &what);
        match outcome {
            Outcome::Done | Outcome::Revealed => DONE.fetch_add(1, Ordering::Relaxed),
            Outcome::Gone | Outcome::Failed(_) => FAILED.fetch_add(1, Ordering::Relaxed),
            Outcome::Declined => 0,
        };
        then(outcome);
    });
    if let Err(error) = spawned {
        // The closure is gone with the place it held and with `then`: the caller is told there was no room.
        log::warn!("could not start a thread for opening something: {error}");
        return Err(Refused::Full);
    }
    Ok(())
}

/// Development builds only: `WOWOS_OPEN_STALL=<seconds>` makes every call wait that long on its own thread
/// before it does anything, as an item on a share that has gone away would make it, so that a test can fill
/// the three places and see the fourth refused, a place given up, and nothing else wait. At most ten minutes.
#[cfg(debug_assertions)]
fn stall() {
    if let Some(seconds) = std::env::var("WOWOS_OPEN_STALL").ok().and_then(|text| stall_seconds(&text)) {
        log::debug!("open: held for {seconds} s by the test hook");
        thread::sleep(std::time::Duration::from_secs(seconds));
    }
}

#[cfg(not(debug_assertions))]
fn stall() {}

/// The seconds the hook asks for: a whole number, cut to ten minutes; anything else is no hook.
#[cfg(debug_assertions)]
fn stall_seconds(text: &str) -> Option<u64> {
    text.trim().parse::<u64>().ok().filter(|seconds| *seconds > 0).map(|seconds| seconds.min(600))
}

/// What the thread of a call does: waits for the hook, looks at the item, and, unless this is a dry run,
/// asks Windows.
fn perform(job: Job, what: &str) -> Outcome {
    crate::commands::note_thread("open");
    let _com = ComGuard::for_shell_execute();
    stall();
    // The item of a person's, if the job is about one: where it is, and whether it is there.
    let item = match &job {
        Job::Open { target, check: true, folder } => Some((target.as_str(), *folder)),
        Job::Reveal { path, check: true } => Some((path.as_str(), false)),
        _ => None,
    };
    let remote = item.map(|(path, _)| places::remote_place(path).is_some());
    if let (Some((path, folder)), Some(false)) = (item, remote)
        && !is_there(path, folder)
    {
        return Outcome::Gone;
    }
    let only_shown = only_shown(&job, remote, files::path_runs);
    // After the look at the item and before the call: a dry run is the same as a real one up to here.
    if crate::dry::would(&dry_words(what, remote, only_shown)) {
        return match job {
            Job::Open { .. } if !only_shown => Outcome::Done,
            Job::Open { .. } | Job::Reveal { .. } => Outcome::Revealed,
        };
    }
    match job {
        Job::Open { target, check, .. } if !only_shown => match after_open(check, control::open_default(&target)) {
            Step::Finished(outcome) => outcome,
            Step::ShowInstead => from_reveal(control::reveal(&target)),
        },
        Job::Open { target: path, .. } | Job::Reveal { path, .. } => from_reveal(control::reveal(&path)),
    }
}

/// Pure: whether a job to open a folder is turned into showing it in the folder it is in. That is so for a
/// folder on a network place whose name ends as a program's does (`tools.exe`). A local folder is looked
/// at just before it is opened (`is_there`); a look at a network place would prove little, since what
/// answers there can say "a folder" now and hand over a file of that name a moment later, and opening
/// that would run it. Any other name is safe whatever it turns into. `runs` is the library's rule about names.
fn only_shown(job: &Job, remote: Option<bool>, runs: impl FnOnce(&str) -> bool) -> bool {
    match job {
        Job::Open { target, check: true, folder: true } => remote == Some(true) && runs(target),
        _ => false,
    }
}

/// The words of the dry run's line: `what`, for a person's item whether its place is a network one, and
/// whether an open has become a showing (see `only_shown`).
fn dry_words(what: &str, remote: Option<bool>, only_shown: bool) -> String {
    let place = match remote {
        Some(true) => ", place=network",
        Some(false) => ", place=local",
        None => "",
    };
    let instead = if only_shown { ", shown in its folder" } else { "" };
    format!("{what}{place}{instead}")
}

/// What to do after Windows answered an open.
#[derive(Debug, PartialEq, Eq)]
enum Step {
    Finished(Outcome),
    /// No program is registered for this kind of file: show the item in its folder instead.
    ShowInstead,
}

/// Pure: an open that found no program for a file of the person's is turned into showing it in its
/// folder; a person who said no to Windows' own question ended it; any other failure is Windows saying no.
fn after_open(check: bool, answer: Result<(), u32>) -> Step {
    match answer {
        Err(control::NO_ASSOCIATION) if check => Step::ShowInstead,
        answer => Step::Finished(ended(answer, Outcome::Done)),
    }
}

fn from_reveal(answer: Result<(), u32>) -> Outcome {
    ended(answer, Outcome::Revealed)
}

/// How a call ended, by its error number: `well` when there was none.
fn ended(answer: Result<(), u32>, well: Outcome) -> Outcome {
    match answer {
        Ok(()) => well,
        Err(control::DECLINED) => Outcome::Declined,
        Err(code) => Outcome::Failed(code),
    }
}

/// Whether a local item is there: it can be looked at, and when it was found as a folder it still is
/// one (a folder that has been replaced by a file of the same name must not be handed over as one:
/// opening it would run it). Only an answer of "not found" says it is gone; an item that cannot be
/// looked at for another reason (no right to) is left to Windows to open or refuse.
fn is_there(path: &str, folder: bool) -> bool {
    use std::fs;
    use std::io::ErrorKind;
    let seen = match fs::symlink_metadata(path) {
        Ok(seen) => seen,
        Err(error) => return error.kind() != ErrorKind::NotFound,
    };
    if !folder || seen.is_dir() {
        return true;
    }
    // A link to a folder, or a junction: what it leads to is what counts. Where that cannot be told, it is
    // let through to Windows.
    seen.file_type().is_symlink() && fs::metadata(path).map(|target| target.is_dir()).unwrap_or(true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::sync::{Arc, Barrier};
    use std::time::Duration;

    fn set_of_its_own(most: usize) -> &'static Slots {
        Box::leak(Box::new(Slots::new("test opens", most)))
    }

    /// Waits until every place of `slots` is back. A thread passes its answer on with `then` and gives its place back a moment later, so a
    /// test that has heard the answer and asks for a place at once may find it still taken, which on a busy computer it often does.
    fn wait_until_free(slots: &Slots) {
        let began = std::time::Instant::now();
        while slots.under_way() != 0 && began.elapsed() < Duration::from_secs(10) {
            thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(slots.under_way(), 0, "the places are given back");
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("wowos-opener-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    // What an open that failed turns into -------------------------------------------------------------

    #[test]
    fn an_open_that_found_no_program_for_a_file_of_the_persons_is_shown_in_its_folder_instead() {
        assert_eq!(after_open(true, Ok(())), Step::Finished(Outcome::Done));
        assert_eq!(after_open(true, Err(control::NO_ASSOCIATION)), Step::ShowInstead);
        assert_eq!(after_open(true, Err(5)), Step::Finished(Outcome::Failed(5)));
        assert_eq!(after_open(true, Err(2)), Step::Finished(Outcome::Failed(2)));
        // An address or a settings page is not a file: no showing in a folder for it.
        assert_eq!(after_open(false, Err(control::NO_ASSOCIATION)), Step::Finished(Outcome::Failed(control::NO_ASSOCIATION)));
        assert_eq!(after_open(false, Ok(())), Step::Finished(Outcome::Done));
    }

    #[test]
    fn a_person_who_said_no_to_windows_question_did_not_see_a_failure() {
        for check in [true, false] {
            assert_eq!(after_open(check, Err(control::DECLINED)), Step::Finished(Outcome::Declined), "check {check}");
        }
        assert_eq!(from_reveal(Err(control::DECLINED)), Outcome::Declined);
    }

    #[test]
    fn a_network_folder_named_like_a_program_is_shown_and_every_other_folder_is_opened() {
        let folder = |target: &str| Job::Open { target: target.to_owned(), check: true, folder: true };
        let runs = |path: &str| path.ends_with(".exe");
        assert!(only_shown(&folder(r"\\nas\share\tools.exe"), Some(true), runs), "it could be a program by now");
        assert!(!only_shown(&folder(r"\\nas\share\Reports"), Some(true), runs), "no name of a program");
        // A local one is looked at just before the call instead.
        assert!(!only_shown(&folder(r"C:\Work\tools.exe"), Some(false), runs));
        assert!(!only_shown(&folder(r"C:\Work\tools.exe"), None, runs));
        // A file is decided about before it comes here, and an address or an item of Windows is no folder of the person's.
        let file = Job::Open { target: r"\\nas\share\tools.exe".to_owned(), check: true, folder: false };
        assert!(!only_shown(&file, Some(true), runs));
        assert!(!only_shown(&Job::open("explorer.exe"), None, runs));
        assert!(!only_shown(&Job::Reveal { path: r"\\nas\share\tools.exe".to_owned(), check: true }, Some(true), runs), "shown already");
        // With the rule the program really uses.
        assert!(only_shown(&folder(r"\\nas\share\tools.exe"), Some(true), files::path_runs));
        assert!(only_shown(&folder(r"\\nas\share\setup.MSI"), Some(true), files::path_runs));
        assert!(!only_shown(&folder(r"\\nas\share\Reports 2026"), Some(true), files::path_runs));
    }

    #[test]
    fn showing_in_a_folder_ends_as_revealed_or_as_the_number_windows_gave() {
        assert_eq!(from_reveal(Ok(())), Outcome::Revealed);
        assert_eq!(from_reveal(Err(3)), Outcome::Failed(3));
    }

    // Looking at the item ---------------------------------------------------------------------------------

    #[test]
    fn an_item_that_is_not_there_is_gone_and_one_that_is_there_is_not() {
        let dir = scratch("there");
        let file = dir.join("Notes.txt");
        std::fs::write(&file, "x").unwrap();
        let folder = dir.join("Reports");
        std::fs::create_dir(&folder).unwrap();
        assert!(is_there(file.to_str().unwrap(), false));
        assert!(is_there(folder.to_str().unwrap(), false));
        assert!(is_there(folder.to_str().unwrap(), true));
        assert!(!is_there(dir.join("Budget.xlsx").to_str().unwrap(), false));
        assert!(!is_there(dir.join("Budget.xlsx").to_str().unwrap(), true));
        assert!(!is_there(dir.join("no").join("such").join("folder").to_str().unwrap(), false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_that_has_been_replaced_by_a_file_is_not_handed_over_as_a_folder() {
        let dir = scratch("replaced");
        let was_a_folder = dir.join("tools.exe");
        std::fs::write(&was_a_folder, "not a folder any more").unwrap();
        assert!(!is_there(was_a_folder.to_str().unwrap(), true), "found as a folder, now a file");
        assert!(is_there(was_a_folder.to_str().unwrap(), false), "found as a file, still one");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // The words of the dry run ------------------------------------------------------------------------------

    #[test]
    fn a_dry_line_for_a_persons_item_says_where_it_is_and_nothing_else_says_so() {
        assert_eq!(dry_words("open a file, kind=pdf", Some(false), false), "open a file, kind=pdf, place=local");
        assert_eq!(dry_words("open a file, kind=folder", Some(true), false), "open a file, kind=folder, place=network");
        assert_eq!(dry_words("open a file, kind=folder", Some(true), true), "open a file, kind=folder, place=network, shown in its folder");
        assert_eq!(dry_words("show a file in its folder, kind=txt", Some(false), false), "show a file in its folder, kind=txt, place=local");
        assert_eq!(dry_words("open an address", None, false), "open an address");
        assert_eq!(dry_words("run the action open-logs", None, false), "run the action open-logs");
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_stall_hook_takes_a_whole_number_of_seconds_and_cuts_it_to_ten_minutes() {
        assert_eq!(stall_seconds("5"), Some(5));
        assert_eq!(stall_seconds(" 30 "), Some(30));
        assert_eq!(stall_seconds("600"), Some(600));
        assert_eq!(stall_seconds("601"), Some(600));
        assert_eq!(stall_seconds("999999"), Some(600));
        for text in ["", "0", "-3", "1.5", "soon", "99999999999999999999"] {
            assert_eq!(stall_seconds(text), None, "{text:?}");
        }
    }

    // The places and the thread -------------------------------------------------------------------------------

    fn answer_with(outcome: Outcome) -> impl FnOnce(Job, &str) -> Outcome + Send + 'static {
        move |_, _| outcome
    }

    #[test]
    fn a_job_is_done_on_a_thread_of_its_own_and_the_answer_is_passed_on_there() {
        let slots = set_of_its_own(3);
        let (send, receive) = mpsc::channel();
        let caller = thread::current().id();
        let work = move |_: Job, _: &str| {
            assert_ne!(thread::current().id(), caller, "not on the calling thread");
            assert_eq!(thread::current().name(), Some("wowos-open"));
            Outcome::Revealed
        };
        hand_with(slots, "Key", Job::open("x"), "open an item", work, move |outcome| {
            let _ = send.send((outcome, thread::current().name().map(str::to_owned)));
        })
        .expect("room");
        let (outcome, thread_name) = receive.recv_timeout(Duration::from_secs(10)).expect("answered");
        assert_eq!(outcome, Outcome::Revealed);
        assert_eq!(thread_name.as_deref(), Some("wowos-open"), "`then` is called on that thread");
    }

    #[test]
    fn the_place_is_taken_before_the_thread_and_given_back_when_it_ends() {
        let slots = set_of_its_own(3);
        let (release, hold) = mpsc::channel::<()>();
        let (ended, wait_for_end) = mpsc::channel();
        hand_with(slots, "a", Job::open("a"), "open an item", move |_, _| {
            let _ = hold.recv_timeout(Duration::from_secs(10));
            Outcome::Done
        }, move |outcome| {
            let _ = ended.send(outcome);
        })
        .expect("room");
        assert_eq!(slots.under_way(), 1);
        release.send(()).unwrap();
        assert_eq!(wait_for_end.recv_timeout(Duration::from_secs(10)).unwrap(), Outcome::Done);
        // `then` is called before the place goes back; the place is back a moment later.
        wait_until_free(slots);
    }

    #[test]
    fn the_same_thing_twice_and_a_fourth_thing_are_refused_without_a_thread_or_an_answer() {
        let slots = set_of_its_own(3);
        let gate = Arc::new(Barrier::new(4));
        let hold = |gate: Arc<Barrier>| move |_: Job, _: &str| {
            gate.wait();
            Outcome::Done
        };
        let (answers, answered) = mpsc::channel();
        for key in ["a", "b", "c"] {
            let answers = answers.clone();
            hand_with(slots, key, Job::open(key), "open an item", hold(gate.clone()), move |o| {
                let _ = answers.send(o);
            })
            .expect("room");
        }
        let refused_then = |label: &'static str| {
            move |_: Outcome| {
                panic!("`then` of a refused call ran: {label}");
            }
        };
        // The same key, whatever its letter case.
        assert_eq!(hand_with(slots, "A", Job::open("a"), "x", answer_with(Outcome::Done), refused_then("same")), Err(Refused::Same));
        assert_eq!(hand_with(slots, "d", Job::open("d"), "x", answer_with(Outcome::Done), refused_then("full")), Err(Refused::Full));
        assert_eq!(slots.under_way(), 3);
        assert_eq!(slots.dropped(), 2);
        gate.wait();
        for _ in 0..3 {
            assert_eq!(answered.recv_timeout(Duration::from_secs(10)).unwrap(), Outcome::Done);
        }
    }

    #[test]
    fn a_job_that_could_not_get_a_thread_is_not_called_back_and_leaves_its_place_free() {
        // What `hand_with` does when the thread cannot be made is to drop the closure that holds the place
        // and `then`; this is that, done by hand on the set.
        let slots = set_of_its_own(1);
        let place = slots.take("a").expect("room");
        let then = move |_: Outcome| {
            let _kept = &place;
        };
        assert_eq!(slots.under_way(), 1);
        drop(then);
        assert_eq!(slots.under_way(), 0);
    }

    #[test]
    fn jobs_are_counted_as_done_or_failed_by_how_they_ended() {
        let slots = set_of_its_own(3);
        let before = counts();
        let (send, receive) = mpsc::channel();
        for (key, outcome) in [("a", Outcome::Done), ("b", Outcome::Revealed), ("c", Outcome::Gone)] {
            let send = send.clone();
            hand_with(slots, key, Job::open(key), "x", answer_with(outcome), move |o| {
                let _ = send.send(o);
            })
            .expect("room");
        }
        for _ in 0..3 {
            receive.recv_timeout(Duration::from_secs(10)).unwrap();
        }
        // The three places are given back a moment after their answers were passed on, and the fourth job needs one of them.
        wait_until_free(slots);
        hand_with(slots, "d", Job::open("d"), "x", answer_with(Outcome::Failed(5)), {
            let send = send.clone();
            move |o| {
                let _ = send.send(o);
            }
        })
        .expect("room");
        receive.recv_timeout(Duration::from_secs(10)).unwrap();
        let after = counts();
        // Other tests may count too: at least these.
        assert!(after.done >= before.done + 2);
        assert!(after.failed >= before.failed + 2);
    }
}
