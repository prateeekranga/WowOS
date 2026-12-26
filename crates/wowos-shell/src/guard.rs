//! A small second program that does one thing: wait for the shell to end, and put the taskbar
//! back if the shell did not manage to.
//!
//! It is started before anything is hidden and must be watching before anything is hidden. It
//! holds no windows, loads no interface and uses almost no memory. If the shell ends normally
//! it finds nothing to do and ends too.
//!
//! The guard is needed exactly when someone ends the shell by force, so it must not be ended by
//! the same stroke. That rules out the obvious arrangement of a second copy of the shell's own
//! program started as its child:
//!
//! - ending every `wowos.exe` by name would end it, so it is a program with a name of its own,
//!   `wowos-guard.exe`, kept beside the shell's;
//! - ending the shell "and its process tree" would end it, so it is not the shell's child. The
//!   shell starts a go-between, the go-between starts the guard and ends at once, and a process
//!   whose parent has gone belongs to nobody's tree. See [`launch`].
//!
//! The shell cannot hold a handle to a process it did not start, so the guard shows that it is
//! alive another way: by holding a named event for as long as it runs. See [`is_watching`].

use std::os::windows::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::CloseHandle;
use windows::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CreateEventW, DETACHED_PROCESS, INFINITE, OpenEventW, OpenProcess, PROCESS_SYNCHRONIZE,
    SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject,
};
use windows::core::PCWSTR;

use crate::taskbar::{self, Outcome, Whose};
use crate::util::wide;

/// The guard's program, kept in the same folder as the shell's.
pub const EXE_NAME: &str = "wowos-guard.exe";
/// The argument, after the process id, that makes the guard's program watch rather than start
/// another copy of itself to do the watching.
pub const WATCH: &str = "--watch";

/// How long the shell waits for its guard to be watching.
const READY_WAIT: Duration = Duration::from_secs(5);
/// How many times, a second apart, the guard tries to put things back. Explorer may be
/// restarting at the very moment it is needed.
const RESTORE_TRIES: u32 = 45;

fn watching_name(pid: u32) -> Vec<u16> {
    wide(&format!("Local\\WowOS.Guard.Watching.{pid}"))
}

/// Starts a program with no console and nothing inherited, outside any job we were started in
/// where Windows allows it. Where the job forbids that, a process inside it is still far
/// better than none.
fn spawn_detached(exe: &Path, args: &[&str]) -> std::io::Result<Child> {
    let spawn = |flags: u32| {
        Command::new(exe)
            .args(args)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .creation_flags(flags)
            .spawn()
    };
    spawn(DETACHED_PROCESS.0 | CREATE_BREAKAWAY_FROM_JOB.0).or_else(|_| spawn(DETACHED_PROCESS.0))
}

/// Whether a guard is watching process `pid` right now.
pub fn is_watching(pid: u32) -> bool {
    let name = watching_name(pid);
    // SAFETY: the name is null-terminated; the handle is closed at once. Holding it any longer
    // would keep the event alive after the guard had gone, and so make this answer a lie.
    unsafe {
        match OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, false, PCWSTR(name.as_ptr())) {
            Ok(event) => {
                let _ = CloseHandle(event);
                true
            }
            Err(_) => false,
        }
    }
}

/// Starts a guard for this process and waits until it is watching. `shell` is this program;
/// the guard's program is looked for beside it. Returns whether a guard is now watching.
pub fn start(shell: &Path) -> bool {
    let exe = shell.with_file_name(EXE_NAME);
    if !exe.is_file() {
        log::warn!("{EXE_NAME} is not beside the program, so nothing could put the taskbar back after a crash");
        return false;
    }
    let pid = std::process::id();
    if let Err(error) = spawn_detached(&exe, &[&pid.to_string()]) {
        log::warn!("cannot start the guard: {error}");
        return false;
    }
    let deadline = Instant::now() + READY_WAIT;
    while Instant::now() < deadline {
        if is_watching(pid) {
            return true;
        }
        thread::sleep(Duration::from_millis(20));
    }
    log::warn!("the guard did not start watching in time");
    false
}

/// The go-between's whole life: start the guard proper, then end, which leaves the guard with
/// no living parent. `guard` is the guard's own program. Returns whether it was started.
pub fn launch(guard: &Path, pid: u32) -> bool {
    spawn_detached(guard, &[&pid.to_string(), WATCH]).is_ok()
}

/// The guard's whole life: waits for process `pid` to end, then undoes whatever that process
/// left hidden. Returns what it had to do.
pub fn watch(pid: u32) -> Outcome {
    // SAFETY: handles are closed before returning; a process that has already gone simply
    // cannot be opened, and then there is nothing to wait for.
    unsafe {
        if let Ok(process) = OpenProcess(PROCESS_SYNCHRONIZE, false, pid) {
            // This event existing is the whole message: the shell looks for it by name, and it
            // lasts exactly as long as we hold it.
            let name = watching_name(pid);
            let watching = CreateEventW(None, true, true, PCWSTR(name.as_ptr()));
            WaitForSingleObject(process, INFINITE);
            let _ = CloseHandle(process);
            if let Ok(watching) = watching {
                let _ = CloseHandle(watching);
            }
        }
    }
    taskbar::restore_patiently(Whose::Process(pid), RESTORE_TRIES)
}
