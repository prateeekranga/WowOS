//! What the command line asked for.

use wowos_shell::settings;

/// How much of the desktop the shell takes over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Mode {
    /// Touch nothing outside our own windows: no shortcut, no keyboard hook, the taskbar left
    /// alone. What development and automated checks use.
    Safe,
    /// Live beside the Windows taskbar: the bar and dock appear, other windows are kept out from
    /// under them, and Search has its shortcut. The taskbar stays as it is, unless the person has kept
    /// it away (`general.inPlace`) or is trying that for 20 seconds (`trial.rs`). For who asks for it (`--beside`).
    Beside,
    /// Replace the taskbar: hide it, keep room for the bar and dock, and open Search with the
    /// Windows key. The first and the last can still be switched off in Settings, and the logo menu shows the
    /// taskbar for now. What a plain start does: two bars at the foot of the screen are one too many.
    #[default]
    Full,
}

impl Mode {
    pub fn name(self) -> &'static str {
        match self {
            Mode::Safe => "safe",
            Mode::Beside => "beside",
            Mode::Full => "full",
        }
    }
}

/// A job to do instead of starting the shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Errand {
    /// Put the taskbar back and leave. With `orphaned`, only if the copy that hid it is gone.
    RestoreTaskbar { orphaned: bool },
    /// Put back the wallpaper that was there before WowOS's own picture, from the record of it, and leave. For the uninstaller, which asks
    /// for it before it deletes the data that holds the record.
    RestoreWallpaper,
    /// Ask the running copy to quit, as its logo menu does, and wait until it has ended.
    Quit,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Options {
    pub mode: Mode,
    /// Quit by itself after this many seconds, counted from the start of the process and owned by
    /// the watchdog: it also ends a start that never finishes. For automated checks. `0` is a
    /// valid value and ends the program as soon as the watchdog has started.
    pub quit_after: Option<u64>,
    /// Write a line per surface describing its window, then carry on. For automated checks.
    pub report: bool,
    /// Show the welcome at this start as at a first one: the person asked for it (`--welcome`). It is no mode and changes nothing else.
    pub welcome: bool,
    pub errand: Option<Errand>,
}

/// How this copy runs, as far as that decides what it does when the command line names no mode.
#[derive(Clone, Copy, Debug, Default)]
pub struct Setting {
    pub development: bool,
    /// Everything is kept in a throwaway folder (`WOWOS_PROFILE`), which only a test of the program does. It runs on a computer that someone
    /// is using, and must not take their taskbar because a word was forgotten.
    pub profile: bool,
    /// The environment's veto (`WOWOS_SAFE=1`): with it, nothing on the command line can make the shell touch the desktop.
    pub forced_safe: bool,
}

impl Setting {
    /// The mode of a start that names none.
    fn usual(self) -> Mode {
        match self {
            Setting { development: true, .. } => Mode::Safe,
            Setting { profile: true, .. } => Mode::Beside,
            _ => Mode::Full,
        }
    }
}

impl Options {
    pub fn parse(args: impl Iterator<Item = String>, setting: Setting) -> Options {
        let mut options = Options { mode: setting.usual(), ..Default::default() };
        let mut restore = false;
        let mut orphaned = false;
        let mut wallpaper = false;
        let mut quit = false;
        let mut args = args.peekable();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--safe" => options.mode = Mode::Safe,
                "--beside" => options.mode = Mode::Beside,
                "--full" => options.mode = Mode::Full,
                "--report" => options.report = true,
                "--welcome" => options.welcome = true,
                "--quit-after" => options.quit_after = args.next().and_then(|v| v.parse().ok()),
                "--restore-taskbar" => restore = true,
                "--orphaned" => orphaned = true,
                "--restore-wallpaper" => wallpaper = true,
                "--quit" => quit = true,
                _ => {}
            }
        }
        // The way back for the taskbar goes first: it works with and without a copy to ask.
        if restore {
            options.errand = Some(Errand::RestoreTaskbar { orphaned });
        } else if wallpaper {
            options.errand = Some(Errand::RestoreWallpaper);
        } else if quit {
            options.errand = Some(Errand::Quit);
        }
        if setting.forced_safe {
            options.mode = Mode::Safe;
        }
        options
    }

    pub fn from_args(args: impl Iterator<Item = String>) -> Options {
        let forced_safe = std::env::var_os("WOWOS_SAFE").is_some_and(|v| v == "1");
        Options::parse(args, Setting { development: cfg!(debug_assertions), profile: settings::profile_in_use(), forced_safe })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(args: &[&str]) -> Options {
        Options::parse(args.iter().map(|s| s.to_string()), Setting::default())
    }

    #[test]
    fn flags_are_read() {
        assert_eq!(parse(&["--safe"]).mode, Mode::Safe);
        assert_eq!(parse(&["--safe", "--full"]).mode, Mode::Full);
        assert_eq!(parse(&["--full", "--beside"]).mode, Mode::Beside);
        assert_eq!(parse(&["--quit-after", "12"]).quit_after, Some(12));
        assert_eq!(parse(&["--quit-after", "0"]).quit_after, Some(0));
        assert_eq!(parse(&["--quit-after"]).quit_after, None);
        assert_eq!(parse(&["--quit-after", "soon"]).quit_after, None);
        assert!(parse(&["--report"]).report);
    }

    #[test]
    fn the_welcome_is_asked_for_by_its_own_flag_and_is_no_mode() {
        assert!(!parse(&[]).welcome);
        assert!(parse(&["--welcome"]).welcome);
        // It changes nothing else: not the mode, not an errand.
        assert_eq!(parse(&["--welcome"]).mode, Mode::Full);
        assert_eq!(parse(&["--welcome", "--safe"]).mode, Mode::Safe);
        assert_eq!(parse(&["--welcome"]).errand, None);
        assert!(parse(&["--safe", "--welcome"]).welcome);
    }

    #[test]
    fn a_plain_start_takes_the_taskbars_place_and_a_word_leaves_it() {
        assert_eq!(parse(&[]).mode, Mode::Full);
        assert_eq!(parse(&["--beside"]).mode, Mode::Beside);
        // What Windows starts at sign-in names no mode either.
        assert_eq!(parse(&["--unknown"]).mode, Mode::Full);
    }

    #[test]
    fn no_test_and_no_development_build_takes_the_taskbar_without_the_word() {
        let plain = |development, profile| Options::parse(std::iter::empty(), Setting { development, profile, forced_safe: false }).mode;
        assert_eq!((plain(true, false), plain(true, true)), (Mode::Safe, Mode::Safe));
        assert_eq!(plain(false, true), Mode::Beside, "a release build with a throwaway profile");
        let full = |development, profile| Options::parse(["--full".to_string()].into_iter(), Setting { development, profile, forced_safe: false }).mode;
        assert_eq!((full(true, false), full(false, true)), (Mode::Full, Mode::Full), "said, it is done");
    }

    #[test]
    fn the_environment_can_forbid_taking_over() {
        for args in [&["--full"][..], &["--beside"], &[]] {
            let options = Options::parse(args.iter().map(|s| s.to_string()), Setting { forced_safe: true, ..Setting::default() });
            assert_eq!(options.mode, Mode::Safe, "{args:?}");
        }
    }

    #[test]
    fn errands_are_recognised() {
        assert_eq!(parse(&["--restore-taskbar"]).errand, Some(Errand::RestoreTaskbar { orphaned: false }));
        assert_eq!(parse(&["--restore-taskbar", "--orphaned"]).errand, Some(Errand::RestoreTaskbar { orphaned: true }));
        // Orphaned means nothing by itself.
        assert_eq!(parse(&["--orphaned"]).errand, None);
        assert_eq!(parse(&["--quit"]).errand, Some(Errand::Quit));
        assert_eq!(parse(&["--quit", "--restore-taskbar"]).errand, Some(Errand::RestoreTaskbar { orphaned: false }));
        assert_eq!(parse(&["--restore-wallpaper"]).errand, Some(Errand::RestoreWallpaper));
        // The taskbar's way back goes first, and the wallpaper's goes before a request to quit.
        assert_eq!(parse(&["--restore-wallpaper", "--restore-taskbar"]).errand, Some(Errand::RestoreTaskbar { orphaned: false }));
        assert_eq!(parse(&["--quit", "--restore-wallpaper"]).errand, Some(Errand::RestoreWallpaper));
        // Like the other errands it is not a mode: nothing else changes.
        assert_eq!(parse(&["--restore-wallpaper"]).mode, parse(&[]).mode);
        // The option that ends a run after a while is another one, and starts the program.
        assert_eq!(parse(&["--quit-after", "5"]).errand, None);
        assert_eq!(parse(&[]).errand, None);
    }
}
