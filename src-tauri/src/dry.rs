//! The dry switch, for tests of the program on a computer that a person is using.
//!
//! In a development build, `WOWOS_DRY=1` in the environment makes every command that acts on
//! something that is not the program's own say `dry: would <what>` and do nothing, answering what a
//! success would have answered. A key of the person's that lands in Search while a test drives it then
//! cannot start, open, close or shut down anything. The program's own surfaces and the settings of its
//! own profile are not dry.
//!
//! A release build has no such switch: `is_on` is a constant `false` there, and the variable is
//! never read.
//!
//! The words after `would` are fixed and hold no name, id, title, path or address.

/// Whether the text of the variable switches the dry run on: it is set, and is not one of the words
/// for off. Anything else counts as on: a test that sets the variable and means it must never find
/// something started because of how the value was spelled. Only a development build reads the variable.
#[cfg(any(debug_assertions, test))]
fn switched_on_by(value: Option<&str>) -> bool {
    match value.map(|text| text.trim().to_ascii_lowercase()) {
        None => false,
        Some(text) => !matches!(text.as_str(), "" | "0" | "false" | "no" | "off"),
    }
}

/// Whether the environment asks for a dry run. Read once, and only by a development build.
#[cfg(debug_assertions)]
fn asked() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| switched_on_by(std::env::var("WOWOS_DRY").ok().as_deref()))
}

/// A release build never reads the variable.
#[cfg(not(debug_assertions))]
fn asked() -> bool {
    false
}

/// The rule as a statement of its own: only a development build can be dry, whatever is asked.
const fn in_build(debug_build: bool, asked: bool) -> bool {
    debug_build && asked
}

#[cfg(test)]
thread_local! {
    /// Whether a test has switched the dry run on for the thread it runs on.
    static FORCED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// For a test: runs `work` with the dry run on for the calling thread alone, whatever the environment says, and so with the other tests that
/// run beside it not dry. What acts and has asked `dry::would` first does nothing then, which is what a test of a function that acts can see.
#[cfg(test)]
pub fn forced<T>(work: impl FnOnce() -> T) -> T {
    struct Off;
    impl Drop for Off {
        fn drop(&mut self) {
            FORCED.set(false);
        }
    }
    FORCED.set(true);
    let _off = Off;
    work()
}

/// Whether the dry run is on for this run. Always false in a release build.
pub fn is_on() -> bool {
    #[cfg(test)]
    {
        if FORCED.get() {
            return true;
        }
    }
    in_build(cfg!(debug_assertions), asked())
}

/// True, after writing `dry: would <what>` to the log, when the dry run is on: the caller then does
/// nothing and answers what a success would have answered. False, and nothing written, when it is off.
pub fn would(what: &str) -> bool {
    if !is_on() {
        return false;
    }
    log::info!("dry: would {what}");
    true
}

/// Says once, at the start, that the dry run is on, so that a test can see that before it calls anything.
pub fn announce() {
    if is_on() {
        log::info!("dry: outward actions are switched off for this run");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_value_switches_it_on_unless_it_says_off_or_nothing() {
        for on in ["1", "true", "yes", "on", " 1 ", "TRUE", "dry", "2"] {
            assert!(switched_on_by(Some(on)), "{on:?}");
        }
        for off in ["", " ", "0", "false", "False", "no", "NO", "off", " off "] {
            assert!(!switched_on_by(Some(off)), "{off:?}");
        }
        assert!(!switched_on_by(None), "unset is off");
    }

    #[cfg(not(debug_assertions))]
    #[test]
    fn in_a_release_build_the_helper_is_false_and_writes_nothing_whatever_the_environment_says() {
        // SAFETY: a test of its own that sets a variable nobody reads in a release build.
        unsafe { std::env::set_var("WOWOS_DRY", "1") };
        assert!(!is_on());
        assert!(!would("start an app"));
    }

    #[test]
    fn without_the_variable_nothing_is_dry() {
        // The test run is made without it. If someone does set it, there is nothing to check here.
        if std::env::var_os("WOWOS_DRY").is_none() {
            assert!(!is_on());
            assert!(!would("start an app"));
        }
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_helper_in_a_development_build_follows_the_variable_as_read_once() {
        assert_eq!(is_on(), switched_on_by(std::env::var("WOWOS_DRY").ok().as_deref()));
    }

    #[test]
    fn only_a_development_build_can_be_dry_whatever_is_asked() {
        assert!(!in_build(false, true), "a release configuration is never dry");
        assert!(!in_build(false, false));
        assert!(!in_build(true, false));
        assert!(in_build(true, true));
    }
}
