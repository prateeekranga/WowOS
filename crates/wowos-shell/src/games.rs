//! Whether a game has the display, for the few things that must leave a game alone.
//!
//! A full-screen film or browser may have Search opened over it, and that is wanted. A game is another matter: it uses Alt+Space
//! itself, and a window that takes the keyboard from it may send an exclusive full-screen game back to the taskbar. So the shortcuts that
//! work in every program are let go of for as long as a game has the display.
//!
//! A game is an app in front that fills its display (the tracker says so) and that Windows says is one, in either of two ways. It reports
//! a Direct3D full-screen program (`SHQueryUserNotificationState`), or Windows' Game Bar has recognised the program file as a game, which
//! it notes as `MatchedExeFullPath` under `HKCU\System\GameConfigStore\Children`. The first is a call that costs nothing and is asked
//! every look. The second reads the registry, so it is read once for each app that comes to be in front, full screen.

use windows::Win32::UI::Shell::{QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState};

use crate::registry;
use crate::tracker::Snapshot;

/// Where Game Bar keeps a note for each program it has met, and the value of it that names the program file of a game.
const CHILDREN: &str = r"System\GameConfigStore\Children";
const MATCHED: &str = "MatchedExeFullPath";

/// Whether `exe` is one of the program files in `known`, without regard to capitals or to which way the slashes lean.
pub fn is_known(exe: &str, known: &[String]) -> bool {
    let plain = |path: &str| path.trim().replace('/', "\\").to_lowercase();
    let exe = plain(exe);
    !exe.is_empty() && known.iter().any(|path| plain(path) == exe)
}

/// The program file of the app in front, as far as it is known: not for the desktop, nor for a program that Windows does not let us look at.
pub fn exe_in_front(snapshot: &Snapshot) -> Option<&str> {
    let id = snapshot.front.app_id.as_deref()?;
    snapshot.apps.iter().find(|app| app.meta.id == id)?.meta.exe.as_deref()
}

/// Whether Windows says that a program runs full screen with Direct3D, which is what a game does.
pub fn d3d_full_screen() -> bool {
    // SAFETY: a plain call.
    unsafe { SHQueryUserNotificationState() }.is_ok_and(|state| state == QUNS_RUNNING_D3D_FULL_SCREEN)
}

/// The program files that Game Bar has recognised as games. Most of its notes have no such value, and are passed over.
pub fn recognised_files() -> Vec<String> {
    registry::subkeys(CHILDREN).iter().filter_map(|child| registry::read_string(&format!(r"{CHILDREN}\{child}"), MATCHED)).collect()
}

/// What is known about the app in front, so that the registry is read once for each app and the rest of the asking is cheap.
#[derive(Debug, Default)]
pub struct Watch {
    /// While something is in front full screen: its program file, and whether Game Bar knows that file as a game.
    asked: Option<(Option<String>, bool)>,
}

impl Watch {
    pub const fn new() -> Watch {
        Watch { asked: None }
    }

    /// Whether a game has the display now. `fullscreen`: the window in front fills its display, as the tracker says. `exe`: its program
    /// file. `d3d` and `known` are the two questions to Windows; they are asked only when they are needed: neither while nothing is full
    /// screen, `known` once for each program (and once more each time it comes back full screen), and `d3d` not when Game Bar knows the file.
    pub fn playing(&mut self, fullscreen: bool, exe: Option<&str>, d3d: impl FnOnce() -> bool, known: impl FnOnce() -> Vec<String>) -> bool {
        if !fullscreen {
            self.asked = None;
            return false;
        }
        if !self.asked.as_ref().is_some_and(|(was, _)| was.as_deref() == exe) {
            let listed = exe.is_some_and(|exe| is_known(exe, &known()));
            self.asked = Some((exe.map(str::to_owned), listed));
        }
        self.asked.as_ref().is_some_and(|(_, listed)| *listed) || d3d()
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::*;
    use crate::tracker::{AppMeta, AppSnapshot, Front};

    const GAME: &str = r"C:\Games\Quake\quake.exe";

    fn files() -> Vec<String> {
        vec![r"C:\Program Files\Steam\steam.exe".to_owned(), GAME.to_owned()]
    }

    #[test]
    fn a_file_is_known_whatever_its_capitals_and_slashes() {
        assert!(is_known(GAME, &files()));
        assert!(is_known(r"c:\games\QUAKE\Quake.EXE", &files()));
        assert!(is_known("C:/Games/Quake/quake.exe", &files()));
        assert!(is_known(&format!("  {GAME} "), &files()));
        assert!(!is_known(r"C:\Games\Quake\quake2.exe", &files()));
        assert!(!is_known(r"C:\Games\Quake", &files()), "a folder is not its program");
        assert!(!is_known("", &files()) && !is_known("", &[String::new()]), "nothing is not a file");
        assert!(!is_known(GAME, &[]));
    }

    fn snapshot(front: Option<&str>, apps: &[(&str, Option<&str>)]) -> Snapshot {
        let app = |(id, exe): &(&str, Option<&str>)| AppSnapshot {
            meta: AppMeta { id: (*id).to_owned(), name: (*id).to_owned(), aumid: None, exe: exe.map(str::to_owned), elevated: false },
            attention: false,
            windows: Vec::new(),
        };
        Snapshot { apps: apps.iter().map(app).collect(), front: Front { app_id: front.map(str::to_owned), ..Front::default() }, ..Snapshot::default() }
    }

    #[test]
    fn the_file_in_front_is_the_file_of_the_app_in_front() {
        let apps = [("quake", Some(GAME)), ("notepad", Some(r"C:\Windows\notepad.exe")), ("hidden", None)];
        assert_eq!(exe_in_front(&snapshot(Some("quake"), &apps)), Some(GAME));
        assert_eq!(exe_in_front(&snapshot(Some("notepad"), &apps)), Some(r"C:\Windows\notepad.exe"));
        assert_eq!(exe_in_front(&snapshot(Some("hidden"), &apps)), None, "a program that Windows does not let us look at");
        assert_eq!(exe_in_front(&snapshot(Some("gone"), &apps)), None, "an app that has no window any more");
        assert_eq!(exe_in_front(&snapshot(None, &apps)), None, "the desktop is in front");
    }

    /// A Watch with questions that are counted, and answers that can be changed.
    struct Ask {
        d3d: Cell<bool>,
        asked_d3d: Cell<u32>,
        read_known: Cell<u32>,
    }

    impl Ask {
        fn new(d3d: bool) -> Ask {
            Ask { d3d: Cell::new(d3d), asked_d3d: Cell::new(0), read_known: Cell::new(0) }
        }

        fn playing(&self, watch: &mut Watch, fullscreen: bool, exe: Option<&str>) -> bool {
            let d3d = || {
                self.asked_d3d.set(self.asked_d3d.get() + 1);
                self.d3d.get()
            };
            let known = || {
                self.read_known.set(self.read_known.get() + 1);
                files()
            };
            watch.playing(fullscreen, exe, d3d, known)
        }
    }

    #[test]
    fn nothing_is_a_game_while_nothing_is_full_screen_and_nothing_is_asked() {
        let (ask, mut watch) = (Ask::new(true), Watch::new());
        assert!(!ask.playing(&mut watch, false, Some(GAME)));
        assert!(!ask.playing(&mut watch, false, None));
        assert_eq!((ask.asked_d3d.get(), ask.read_known.get()), (0, 0));
    }

    #[test]
    fn a_full_screen_app_is_a_game_when_game_bar_knows_its_file() {
        let (ask, mut watch) = (Ask::new(false), Watch::new());
        assert!(ask.playing(&mut watch, true, Some(GAME)));
        assert_eq!(ask.asked_d3d.get(), 0, "Windows need not be asked when the file says it");
        assert!(!ask.playing(&mut watch, true, Some(r"C:\Windows\notepad.exe")), "another program, and Windows does not call it a game");
    }

    #[test]
    fn a_full_screen_app_is_a_game_when_windows_reports_direct3d_full_screen() {
        let (ask, mut watch) = (Ask::new(true), Watch::new());
        assert!(ask.playing(&mut watch, true, Some(r"C:\Tools\player.exe")));
        // Its file may be one that Windows does not let us look at.
        assert!(ask.playing(&mut watch, true, None));
        ask.d3d.set(false);
        assert!(!ask.playing(&mut watch, true, Some(r"C:\Tools\player.exe")), "a film in a browser, say");
        assert!(!ask.playing(&mut watch, true, None));
    }

    #[test]
    fn the_registry_is_read_once_for_an_app_and_again_for_the_next() {
        let (ask, mut watch) = (Ask::new(false), Watch::new());
        for _ in 0..5 {
            assert!(ask.playing(&mut watch, true, Some(GAME)));
        }
        assert_eq!(ask.read_known.get(), 1, "a look every second does not read it again");
        assert!(!ask.playing(&mut watch, true, Some(r"C:\Windows\notepad.exe")));
        assert!(!ask.playing(&mut watch, true, Some(r"C:\Windows\notepad.exe")));
        assert_eq!(ask.read_known.get(), 2);
        // Back to the first one: it is read for again, as it was not asked about meanwhile.
        assert!(ask.playing(&mut watch, true, Some(GAME)));
        assert_eq!(ask.read_known.get(), 3);
    }

    #[test]
    fn leaving_full_screen_forgets_the_app_so_a_new_note_in_game_bar_is_seen_on_return() {
        let (ask, mut watch) = (Ask::new(false), Watch::new());
        assert!(ask.playing(&mut watch, true, Some(GAME)));
        assert!(!ask.playing(&mut watch, false, Some(GAME)));
        assert!(ask.playing(&mut watch, true, Some(GAME)));
        assert_eq!(ask.read_known.get(), 2);
    }

    #[test]
    fn a_file_that_is_not_known_is_not_looked_for() {
        let (ask, mut watch) = (Ask::new(false), Watch::new());
        assert!(!ask.playing(&mut watch, true, None));
        assert_eq!(ask.read_known.get(), 0, "there is no file to look for");
        assert_eq!(ask.asked_d3d.get(), 1);
    }

    #[test]
    fn what_windows_says_can_be_asked_for_and_is_a_list_of_files_and_a_yes_or_no() {
        // Only reads. Whether this computer has games is not the point: it must answer, and not with empty names.
        assert!(recognised_files().iter().all(|file| !file.trim().is_empty()));
        let _ = d3d_full_screen();
    }
}
