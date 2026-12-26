//! Starting with Windows: one value in the person's own "Run" list, nothing system-wide.
//!
//! The entry is the program's path and nothing else, so what starts at sign-in is the same plain start
//! as a double click: it takes the taskbar's place unless the person has switched that off
//! (`general.hideTaskbar`). It may come before Explorer has a taskbar; the desk then waits for one.

use std::path::Path;

use crate::registry;
use crate::settings;

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
const NAME: &str = "WowOS";
/// The name the value had while the program was called Oriel (up to 0.3.2). An entry under it counts as ours where there is
/// none under today's name, and it is removed whenever ours is written or deleted, so that it is taken over and a copy
/// from that time does not go on starting at sign-in beside this one.
const NAME_BEFORE: &str = "Oriel";

/// Why `change` did not change the list, as the short code the interface turns into a sentence.
///
/// Safe mode touches nothing outside its own windows, and that includes this list.
pub const REFUSED_SAFE: &str = "start-at-login:safe";
/// The program file sits in a build output folder, where the next build can replace or remove it.
pub const REFUSED_BUILD_OUTPUT: &str = "start-at-login:build-output";
/// Windows would not change the list.
pub const REFUSED_REGISTRY: &str = "start-at-login:registry";

/// The command Windows should run at sign-in for a program at `exe`.
pub(crate) fn command_for(exe: &str) -> String {
    format!("\"{exe}\"")
}

/// The command currently registered, if any.
pub fn registered() -> Option<String> {
    registry::read_string(RUN, NAME).or_else(|| registry::read_string(RUN, NAME_BEFORE))
}

/// Whether Windows' list of what starts at sign-in already names the program at `exe`. The entry carries no word that says which start is
/// the one at sign-in (see `the_entry_never_carries_a_mode`), so this is all the list can tell: that this program is known there.
pub fn names(exe: &Path) -> bool {
    names_program(registered().as_deref(), &exe.to_string_lossy())
}

/// `names`, for the command that was read and the program's path. Windows does not tell capitals apart in a path.
fn names_program(registered: Option<&str>, exe: &str) -> bool {
    registered.is_some_and(|command| command.eq_ignore_ascii_case(&command_for(exe)))
}

/// Makes the program at `exe` start at sign-in, or stops it doing so.
pub fn set(enabled: bool, exe: &str) -> bool {
    let done = if enabled { registry::write_string(RUN, NAME, &command_for(exe)) } else { registry::delete_value(RUN, NAME) };
    // Only once ours is as asked: an entry that could not be written must not cost the person the one they had.
    done && registry::delete_value(RUN, NAME_BEFORE)
}

/// Whether the program starts at sign-in, as far as this run may say. Windows' own list is the
/// truth, except under a profile folder, which never looks at it: there the value the profile's
/// settings file holds (`kept`) is all there is.
pub fn enabled(kept: bool) -> bool {
    if settings::profile_in_use() { kept } else { registered().is_some() }
}

/// Whether a program file sits in a build output folder of the development tools: one of the three
/// folders nearest above it holds the `CACHEDIR.TAG` marker that cargo puts in every `target`
/// folder (`target\debug`, `target\<triple>\debug` and `target` itself are all within three). A
/// registered entry there would break at the next clean build. The search stops at three so that
/// a normally installed copy is never taken for one because of a marker far up the tree.
pub fn is_build_output(exe: &Path) -> bool {
    // An empty ancestor (of a bare file name) would stand for the current folder: not a place to look.
    exe.ancestors().skip(1).take(3).filter(|folder| !folder.as_os_str().is_empty()).any(|folder| folder.join("CACHEDIR.TAG").is_file())
}

/// What a request to change the entry comes to. Pure, so that every combination can be tested.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Plan {
    /// Leave Windows' list alone and succeed: the setting is only a setting in the profile's file.
    Skip,
    /// Write the entry, or remove it.
    Write,
    /// Do nothing and say why, with one of the `REFUSED_` codes.
    Refuse(&'static str),
}

/// Decides what to do. In safe mode nothing is touched, in either direction. Under a profile
/// folder the list is not touched either, but the request is not an error. Turning the entry on
/// for a build output is refused; turning it off never is, so an entry made earlier by mistake can
/// always be taken away.
pub(crate) fn plan(enabled: bool, safe: bool, profile: bool, build_output: bool) -> Plan {
    if safe {
        Plan::Refuse(REFUSED_SAFE)
    } else if profile {
        Plan::Skip
    } else if enabled && build_output {
        Plan::Refuse(REFUSED_BUILD_OUTPUT)
    } else {
        Plan::Write
    }
}

/// Makes the program at `exe` start at sign-in, or stops it doing so, if this run may touch the
/// list: see `plan`. `safe` is whether the program runs in safe mode. The error is one of the
/// `REFUSED_` codes, and then nothing was changed.
pub fn change(enabled: bool, exe: &Path, safe: bool) -> Result<(), &'static str> {
    let profile = settings::profile_in_use();
    // Only a request that would write the entry, and turn it on, needs to know where the program file is.
    let build_output = enabled && !safe && !profile && is_build_output(exe);
    match plan(enabled, safe, profile, build_output) {
        Plan::Skip => Ok(()),
        Plan::Refuse(code) => Err(code),
        Plan::Write => set(enabled, &exe.to_string_lossy()).then_some(()).ok_or(REFUSED_REGISTRY),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::path::PathBuf;

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-autostart-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn paths_with_spaces_are_quoted() {
        assert_eq!(command_for(r"C:\Program Files\WowOS\wowos.exe"), r#""C:\Program Files\WowOS\wowos.exe""#);
    }

    #[test]
    fn the_entry_never_carries_a_mode() {
        // What starts at sign-in is a plain start, whatever the current run is.
        assert!(!command_for(r"C:\WowOS\wowos.exe").contains("--"));
    }

    #[test]
    fn the_list_names_a_program_by_the_command_that_set_makes_for_it() {
        let exe = r"C:\Program Files\WowOS\wowos.exe";
        assert!(names_program(Some(&command_for(exe)), exe));
        assert!(names_program(Some(&command_for(&exe.to_uppercase())), exe), "capitals in a path make no difference");
        // Another program, an entry that carries more than the path, and no entry at all.
        assert!(!names_program(Some(&command_for(r"D:\WowOS\wowos.exe")), exe));
        assert!(!names_program(Some(&format!("{} --full", command_for(exe))), exe));
        assert!(!names_program(None, exe));
    }

    #[test]
    fn safe_mode_changes_nothing_in_either_direction() {
        for (profile, build_output) in [(false, false), (false, true), (true, false), (true, true)] {
            assert_eq!(plan(true, true, profile, build_output), Plan::Refuse(REFUSED_SAFE));
            assert_eq!(plan(false, true, profile, build_output), Plan::Refuse(REFUSED_SAFE));
        }
    }

    #[test]
    fn under_a_profile_folder_the_list_is_left_alone_and_that_is_not_an_error() {
        for build_output in [false, true] {
            assert_eq!(plan(true, false, true, build_output), Plan::Skip);
            assert_eq!(plan(false, false, true, build_output), Plan::Skip);
        }
    }

    #[test]
    fn turning_it_on_for_a_build_output_is_refused_and_turning_it_off_never_is() {
        assert_eq!(plan(true, false, false, true), Plan::Refuse(REFUSED_BUILD_OUTPUT));
        assert_eq!(plan(false, false, false, true), Plan::Write);
        assert_eq!(plan(true, false, false, false), Plan::Write);
        assert_eq!(plan(false, false, false, false), Plan::Write);
    }

    #[test]
    fn the_codes_are_the_short_words_the_interface_looks_up() {
        assert_eq!(REFUSED_SAFE, "start-at-login:safe");
        assert_eq!(REFUSED_BUILD_OUTPUT, "start-at-login:build-output");
        assert_eq!(REFUSED_REGISTRY, "start-at-login:registry");
    }

    #[test]
    fn a_program_in_a_cargo_target_folder_is_a_build_output() {
        let root = scratch("target");
        let target = root.join("target");
        fs::create_dir_all(target.join("debug")).unwrap();
        fs::create_dir_all(target.join("x86_64-pc-windows-gnullvm").join("release")).unwrap();
        fs::write(target.join("CACHEDIR.TAG"), "Signature: 8a477f597d28d172789f06886806bc55").unwrap();
        // `target\debug`, and `target\<triple>\release`: the marker is one and two folders above the program's own.
        assert!(is_build_output(&target.join("debug").join("wowos.exe")));
        assert!(is_build_output(&target.join("x86_64-pc-windows-gnullvm").join("release").join("wowos.exe")));
        // Right beside the marker counts too: the folder of the program is the nearest of the three.
        assert!(is_build_output(&target.join("wowos.exe")));
        // The program file itself need not exist.
        assert!(!target.join("debug").join("wowos.exe").exists());
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn an_installed_copy_is_not_taken_for_a_build_output() {
        let root = scratch("installed");
        fs::create_dir_all(root.join("Programs").join("WowOS")).unwrap();
        assert!(!is_build_output(&root.join("Programs").join("WowOS").join("wowos.exe")));
        // A marker further up than the three nearest folders is not looked at.
        fs::write(root.join("CACHEDIR.TAG"), "").unwrap();
        assert!(!is_build_output(&root.join("a").join("b").join("c").join("wowos.exe")));
        assert!(is_build_output(&root.join("a").join("b").join("wowos.exe")));
        // A path that does not exist, or has no folders above it, is simply not one.
        assert!(!is_build_output(Path::new("wowos.exe")));
        assert!(!is_build_output(Path::new("")));
        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn a_marker_that_is_a_folder_is_not_a_marker() {
        let root = scratch("folder-marker");
        fs::create_dir_all(root.join("target").join("CACHEDIR.TAG")).unwrap();
        assert!(!is_build_output(&root.join("target").join("wowos.exe")));
        let _ = fs::remove_dir_all(&root);
    }
}
