//! The welcome that a person sees once, at the very first start: Settings, opened on the word `welcome`, with a few quiet pages in place of its
//! tabs (`ui/src/surfaces/settings/Welcome.svelte`).
//!
//! Whether it comes is one plain function of what is known (`due`). The look thread asks it each time round once the desk has settled, and acts on
//! the answer once (`Greeting`): nothing here runs before the bar and the dock are on the screen, and nothing here can keep the program from
//! starting.
//!
//! A first start is one where neither a settings file nor its last good copy is there yet; that is read once, at the start
//! (`Shared::first_run`), so the welcome still comes in the run that began as a first one. The file comes with the first change, which at a
//! first run is usually the taskbar's pins being taken over (`adopt_taskbar_pins`), and at the latest when the welcome comes onto the screen
//! (`seen`), when the store's own saver is asked to write it though nothing changed. It follows that a first run which ends while the welcome
//! is still held back (a film has the whole display) does not greet at the next start, because the file is there by then. `--welcome`, and
//! the row Show the welcome on About, are for that.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use wowos_shell::{autostart, settings, surface};
use tauri::{Emitter, Manager};

use crate::options::Mode;
use crate::store::{Shared, lock};
use crate::{overlays, shell};

/// How long after the desk has settled the welcome waits: the bar and the dock are to be seen first, and it is no hurry.
const DELAY: Duration = Duration::from_millis(1500);

/// What decides whether the welcome comes now. All but `covered` and `in_use` is known at the start and stays as it is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Case {
    /// The program was started with `--welcome`: the person asked, so only a display that is taken, or something of ours in use, holds it back.
    pub asked: bool,
    /// Neither a settings file nor a copy of one existed at the start: nobody has used WowOS here before (`Shared::first_run`).
    pub first_run: bool,
    pub mode: Mode,
    /// A profile folder of its own (`WOWOS_PROFILE`), which every test of the running program uses: a window that opens by itself would spoil what
    /// they read.
    pub profile: bool,
    /// Windows' list of what starts at sign-in already names this program. The entry has no word that says which start is the one at sign-in
    /// (see `autostart`), but whoever has it is not new here, and this start may be that one.
    pub signed_in: bool,
    /// A game or a film has the whole of a display.
    pub covered: bool,
    /// Search, the App Grid, the view of all windows, a menu or the Control Hub is open: somebody is using the program, and opening Settings
    /// would close it (`in_use`).
    pub in_use: bool,
}

/// What `due` says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Verdict {
    /// Now.
    Show,
    /// Not yet; ask again.
    Wait,
    /// Not at this start.
    Never,
}

/// Whether the welcome comes now. It comes at the first start of a copy that is new to its person, not in safe mode, not under a profile folder
/// of its own, not at sign-in; `--welcome` makes any start such a one. A display that is taken, or something of ours that is open, holds it back
/// until it is free again, in the same run; a start that would never greet waits for nothing.
pub fn due(case: &Case) -> Verdict {
    let new_here = case.first_run && case.mode != Mode::Safe && !case.profile && !case.signed_in;
    if !case.asked && !new_here {
        Verdict::Never
    } else if case.covered || case.in_use {
        Verdict::Wait
    } else {
        Verdict::Show
    }
}

/// The welcome's turn in a run: asked at each look, it says `Show` once and then nothing more, unless that moment turns out to have been a wrong
/// one after all (`again`).
pub struct Greeting {
    case: Case,
    /// When it may come: a moment after the first time it is asked, which is when the desk has settled.
    from: Option<Instant>,
    done: bool,
}

impl Greeting {
    pub fn new(case: Case) -> Greeting {
        Greeting { case, from: None, done: false }
    }

    /// What to do at `now`. `Show` and `Never` are final: the answer is `Never` for the rest of the run, so that it comes once.
    pub fn next(&mut self, now: Instant, covered: bool, in_use: bool) -> Verdict {
        if self.done {
            return Verdict::Never;
        }
        if now < *self.from.get_or_insert(now + DELAY) {
            return Verdict::Wait;
        }
        let verdict = due(&Case { covered, in_use, ..self.case });
        self.done = verdict != Verdict::Wait;
        verdict
    }

    /// The window that `Show` led to was ready at a wrong moment and went again unseen (`Entrance::NotNow`): it goes on asking.
    fn again(&mut self) {
        self.done = false;
    }

    /// One look of the look thread. `covered` is whether a game or a film has a display (the tracker's word, which the shell keeps).
    pub fn tick(&mut self, shared: &Arc<Shared>, covered: bool) {
        if PUT_OFF.swap(false, Ordering::SeqCst) {
            self.again();
        }
        if self.next(Instant::now(), covered, in_use(shared)) == Verdict::Show {
            log::info!("showing the welcome");
            open(shared);
        }
    }
}

/// Whether something of ours is open that opening Settings would close.
fn in_use(shared: &Shared) -> bool {
    overlays::NAMES.iter().any(|name| shared.overlays.is_shown(name)) || shared.panels.is_open()
}

impl Case {
    /// What is known of this start. The sign-in list is read only for a start that could be a first one.
    pub fn at_start(shared: &Shared) -> Case {
        let profile = settings::profile_in_use();
        let mode = shared.options.mode;
        let could_be_new = shared.first_run && mode != Mode::Safe && !profile;
        let signed_in = could_be_new && std::env::current_exe().is_ok_and(|exe| autostart::names(&exe));
        Case { asked: shared.options.welcome, first_run: shared.first_run, mode, profile, signed_in, covered: false, in_use: false }
    }
}

/// When the person last used the keyboard or the pointer, as of the start of the program (`note_start`).
static START_INPUT: Mutex<Option<u32>> = Mutex::new(None);

/// Settings is being made by the program itself, for the welcome, and has not come onto the screen yet. A window that the person asks for
/// is shown as it always was.
static OURS: AtomicBool = AtomicBool::new(false);

/// The window made for the welcome was ready at a wrong moment (`Entrance::NotNow`), so the welcome has still to come.
static PUT_OFF: AtomicBool = AtomicBool::new(false);

/// Written down at the start of the program, so that the welcome can tell whether the person has turned to something else since.
pub fn note_start() {
    *lock(&START_INPUT) = surface::last_input();
}

/// Whether the person has used neither the keyboard nor the pointer since `start`. When Windows does not say, the answer is the careful one.
fn untouched(start: Option<u32>, now: Option<u32>) -> bool {
    start.is_some() && start == now
}

/// Settings has been asked for: the window that comes is the person's, whatever it was being made for.
pub fn asked_for() {
    OURS.store(false, Ordering::SeqCst);
}

/// Shows the welcome, as the program's own doing. On the main thread, where windows are made.
fn open(shared: &Arc<Shared>) {
    crate::previews::on_main(shared, |core| {
        if let Some(window) = core.app.get_webview_window("settings") {
            // The person has opened Settings by now. It turns to the welcome where it is and does not come to the front: they know where they
            // left it, and may be typing in another program.
            let _ = window.emit_to("settings", "settings://section", "welcome");
            seen(core);
            return;
        }
        overlays::open_settings(core, "welcome", None);
        // After that call, which takes the mark off (`asked_for`). The window it has set going cannot be ready before this turn of the main
        // thread is over.
        OURS.store(true, Ordering::SeqCst);
    });
}

/// How a Settings window that has drawn itself comes onto the screen.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Entrance {
    /// As a window does that was asked for: in front, with the keyboard.
    Asked,
    /// Above the others, and the keyboard stays where it is.
    Quiet,
    /// Not at all. Making the window takes a second or so, and in that time a film has taken the display, or the person has opened Search or
    /// a menu. It goes again unseen, and the welcome comes at the next good moment.
    NotNow,
}

/// How the welcome's own window appears. It takes the keyboard only from somebody who has touched nothing since the start, and so is waiting for
/// it: whoever is typing in a program loses not a key.
fn how(in_the_way: bool, untouched: bool) -> Entrance {
    if in_the_way {
        Entrance::NotNow
    } else if untouched {
        Entrance::Asked
    } else {
        Entrance::Quiet
    }
}

/// The Settings window has drawn itself: how it is to appear. On the main thread. One that the person asked for appears as it always did.
pub fn entrance(shared: &Shared) -> Entrance {
    if !OURS.swap(false, Ordering::SeqCst) {
        return Entrance::Asked;
    }
    let in_the_way = shell::display_taken(shared) || in_use(shared);
    let entrance = how(in_the_way, untouched(*lock(&START_INPUT), surface::last_input()));
    if entrance == Entrance::NotNow {
        log::info!("the welcome was ready at a wrong moment; it comes later");
        PUT_OFF.store(true, Ordering::SeqCst);
    } else {
        seen(shared);
    }
    entrance
}

/// The welcome is on the screen. At a first run the settings file is made now, if no change has made it yet, because its absence is what a first
/// run is. At any other start there is one, and showing the welcome changes nothing.
fn seen(shared: &Shared) {
    if shared.first_run {
        shared.keep_settings();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A copy that is new to its person, started the usual way, with nothing in the way.
    fn first() -> Case {
        Case { first_run: true, ..Case::default() }
    }

    #[test]
    fn it_is_due_at_the_first_start_and_at_no_other() {
        assert_eq!(due(&first()), Verdict::Show);
        assert_eq!(due(&Case::default()), Verdict::Never, "a settings file is there: this is somebody who has had WowOS before");
        for mode in [Mode::Beside, Mode::Full] {
            assert_eq!(due(&Case { mode, ..first() }), Verdict::Show, "{mode:?}");
        }
    }

    #[test]
    fn it_is_not_due_in_safe_mode_under_a_profile_folder_or_at_sign_in() {
        assert_eq!(due(&Case { mode: Mode::Safe, ..first() }), Verdict::Never);
        assert_eq!(due(&Case { profile: true, ..first() }), Verdict::Never);
        assert_eq!(due(&Case { signed_in: true, ..first() }), Verdict::Never);
    }

    #[test]
    fn asking_for_it_makes_any_start_one_that_shows_it() {
        let asked = Case { asked: true, ..Case::default() };
        assert_eq!(due(&asked), Verdict::Show, "with a settings file");
        assert_eq!(due(&Case { mode: Mode::Safe, ..asked }), Verdict::Show);
        assert_eq!(due(&Case { profile: true, ..asked }), Verdict::Show, "a test of the running program says so itself");
        assert_eq!(due(&Case { signed_in: true, ..asked }), Verdict::Show);
        assert_eq!(due(&Case { first_run: true, ..asked }), Verdict::Show);
    }

    #[test]
    fn a_display_that_is_taken_or_something_in_use_holds_it_back_and_does_not_end_the_wait() {
        for held in [Case { covered: true, ..first() }, Case { in_use: true, ..first() }, Case { covered: true, in_use: true, ..first() }] {
            assert_eq!(due(&held), Verdict::Wait, "{held:?}");
            assert_eq!(due(&Case { asked: true, ..held }), Verdict::Wait, "also when it is asked for: not over a film");
        }
        // What would never come does not wait for a display either.
        assert_eq!(due(&Case { covered: true, ..Case::default() }), Verdict::Never);
        assert_eq!(due(&Case { covered: true, profile: true, ..first() }), Verdict::Never);
    }

    #[test]
    fn it_comes_once_a_moment_after_the_desk_has_settled() {
        let start = Instant::now();
        let mut greeting = Greeting::new(first());
        assert_eq!(greeting.next(start, false, false), Verdict::Wait, "the first time it is asked, the desk has just settled");
        assert_eq!(greeting.next(start + DELAY - Duration::from_millis(1), false, false), Verdict::Wait);
        assert_eq!(greeting.next(start + DELAY, false, false), Verdict::Show);
        for later in 1..4 {
            assert_eq!(greeting.next(start + DELAY * (later + 1), false, false), Verdict::Never, "once");
        }
    }

    #[test]
    fn a_film_puts_it_off_to_the_moment_the_display_is_free_in_the_same_run() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut greeting = Greeting::new(first());
        assert_eq!(greeting.next(at(0), true, false), Verdict::Wait);
        assert_eq!(greeting.next(at(5), true, false), Verdict::Wait, "the delay is over and the film is on");
        assert_eq!(greeting.next(at(60), false, true), Verdict::Wait, "Search is open");
        assert_eq!(greeting.next(at(61), false, false), Verdict::Show);
        assert_eq!(greeting.next(at(62), false, false), Verdict::Never);
    }

    #[test]
    fn a_window_that_was_ready_at_a_wrong_moment_is_made_again_at_the_next_good_one() {
        let start = Instant::now();
        let at = |seconds: u64| start + Duration::from_secs(seconds);
        let mut greeting = Greeting::new(first());
        assert_eq!(greeting.next(at(0), false, false), Verdict::Wait);
        assert_eq!(greeting.next(at(5), false, false), Verdict::Show);
        // A film began while the window was being made, and it went again unseen.
        greeting.again();
        assert_eq!(greeting.next(at(6), true, false), Verdict::Wait);
        assert_eq!(greeting.next(at(7200), false, false), Verdict::Show);
        assert_eq!(greeting.next(at(7201), false, false), Verdict::Never);
    }

    #[test]
    fn a_start_that_never_greets_is_told_so_once_and_then_leaves_the_displays_alone() {
        let start = Instant::now();
        let mut greeting = Greeting::new(Case::default());
        assert_eq!(greeting.next(start, true, true), Verdict::Wait);
        assert_eq!(greeting.next(start + DELAY, true, true), Verdict::Never);
        assert_eq!(greeting.next(start + DELAY * 2, false, false), Verdict::Never);
    }

    #[test]
    fn nothing_has_been_touched_only_while_the_time_that_windows_gives_stays_the_same() {
        assert!(untouched(Some(5000), Some(5000)));
        assert!(!untouched(Some(5000), Some(5016)));
        // When Windows does not say, the answer is the careful one.
        assert!(!untouched(None, Some(5000)));
        assert!(!untouched(Some(5000), None));
        assert!(!untouched(None, None));
    }

    #[test]
    fn the_keyboard_is_only_for_somebody_who_has_touched_nothing_since_the_start() {
        assert_eq!(how(false, true), Entrance::Asked, "whoever has done nothing since is waiting for it");
        assert_eq!(how(false, false), Entrance::Quiet, "whoever has may be typing in another program");
        for untouched in [true, false] {
            assert_eq!(how(true, untouched), Entrance::NotNow, "a film has begun since, or Search is open");
        }
    }
}
