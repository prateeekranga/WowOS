//! Opening files with a chosen app, which is what dropping them on its icon asks for.
//!
//! Windows has no one way to do this. An ordinary program is given the files on its command line, after the
//! arguments its shortcut has, which is what Windows itself does with files that are dropped on a shortcut. Such a
//! program is given whatever is dropped: whether it can do anything with it only the program knows. An app
//! that came as a package is opened by Windows, with files of the kinds it is registered for and with no others.
//!
//! The paths come from another program, the one the drag began in. So each is looked at before it gets into
//! a command line ([`is_usable`]), and a program whose command line is a language of its own is never given
//! one ([`takes_paths`]).

use windows::Win32::System::Com::{IBindCtx, IDataObject};
use windows::Win32::UI::Shell::{
    ASSOC_FILTER_NONE, BHID_DataObject, IAssocHandler, IObjectWithAppUserModelID, SHAssocEnumHandlers, SHCreateShellItemArrayFromIDLists,
};
use windows::core::{HSTRING, Interface};

use crate::apps::{Host, host_of};
use crate::catalog::{self, Entry, is_file_manager};
use crate::control::{self, ItemList, win32_code};
use crate::places;
use crate::util::take_pwstr;

/// The most characters a command line may have, the program's own path included. Windows' limit is 32,767.
const LONGEST: usize = 32_700;

/// The most kinds of file that are looked up for one drag, and the most shortcuts that are followed.
const MOST_KINDS: usize = 8;
const MOST_SHORTCUTS: usize = 256;

/// The error number reported for files that could not be put on a command line: Windows' own for a name that is too long.
const TOO_LONG: u32 = 206;

/// Programs that are not given the path of a dropped file. What follows their name on a command line is commands in a
/// language of their own, in which a character of a file's name can end one command and begin the next, or
/// is run whatever it is.
const NOT_GIVEN_PATHS: [&str; 17] = [
    "bash.exe",
    "cmd.exe",
    "conhost.exe",
    "control.exe",
    "cscript.exe",
    "explorer.exe",
    "mshta.exe",
    "msiexec.exe",
    "openconsole.exe",
    "powershell.exe",
    "pwsh.exe",
    "regsvr32.exe",
    "rundll32.exe",
    "wscript.exe",
    "wsl.exe",
    "wslg.exe",
    "wt.exe",
];

/// How files are handed to an app.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Way {
    /// An ordinary program: on its command line, after the arguments its shortcut has.
    Program { file: String, arguments: String },
    /// An app that came as a package, by its identifier: Windows opens them with it.
    Package { aumid: String },
}

/// The last part of a path.
fn name_of(path: &str) -> &str {
    path.rsplit(['\\', '/']).next().unwrap_or(path)
}

/// Whether a program may be given the path of a file on its command line.
fn takes_paths(file: &str) -> bool {
    let name = name_of(file).to_lowercase();
    name.ends_with(".exe") && !NOT_GIVEN_PATHS.contains(&name.as_str()) && host_of(file) == Host::No
}

/// Whether an identifier is one that Windows gives to an app in a package: `Family_publisher!App`.
fn is_packaged(id: &str) -> bool {
    id.split_once('!').is_some_and(|(family, app)| !app.is_empty() && family.contains('_') && !family.contains(['\\', '/']))
}

/// How files are handed to the app `id`, or none when it is not given any. `listed` is its entry in the list of installed
/// apps, `exe` the program file it runs from as far as that is known.
pub fn way(id: &str, listed: Option<&Entry>, exe: Option<&str>) -> Option<Way> {
    if is_file_manager(id) {
        return None;
    }
    // The list comes first: it has the shortcut's arguments, without which some programs are another app (a web page kept as an
    // app is its browser with an argument).
    if let Some(program) = listed.and_then(|entry| entry.program.as_ref()) {
        return takes_paths(&program.file).then(|| Way::Program { file: program.file.clone(), arguments: program.arguments.clone() });
    }
    if is_packaged(id) {
        return Some(Way::Package { aumid: id.to_owned() });
    }
    // Listed, but not as a program: a script, a console of Windows'. It is not given files.
    if listed.is_some() {
        return None;
    }
    exe.filter(|exe| takes_paths(exe)).map(|exe| Way::Program { file: exe.to_owned(), arguments: String::new() })
}

/// Whether a path can go between quotes on a command line and mean only itself: a full path, so that it cannot
/// be taken for an option, with no quote and no control character, neither of which a file's name can have.
fn is_usable(path: &str) -> bool {
    let mut chars = path.chars();
    let drive = chars.next().is_some_and(|c| c.is_ascii_alphabetic()) && chars.next() == Some(':') && chars.next() == Some('\\');
    // `\\server\share\…` and the long spelling `\\?\…`; not `\\.\…`, which names devices.
    let network = path.strip_prefix(r"\\").is_some_and(|rest| !rest.is_empty() && !rest.starts_with(['\\', '.', '/']));
    (drive || network) && !path.chars().any(|c| c == '"' || c.is_control())
}

/// The arguments of a program with the paths after them, each between quotes. None when one of them cannot be put there or
/// when it all is longer than Windows passes on.
fn command_line(file: &str, arguments: &str, paths: &[String]) -> Option<String> {
    let mut line = arguments.trim().to_owned();
    for path in paths {
        if !is_usable(path) {
            return None;
        }
        if !line.is_empty() {
            line.push(' ');
        }
        line.push('"');
        line.push_str(path);
        // Before a closing quote a backslash would take the quote's meaning away; two of them stand for one. Only the root of
        // a drive ends in one.
        line.extend(path.chars().rev().take_while(|c| *c == '\\'));
        line.push('"');
        // Not measured at the end only: what is dropped can be thousands of files.
        if line.len() > LONGEST * 3 {
            return None;
        }
    }
    // The path of the program between quotes, a space, the rest.
    let long = file.encode_utf16().count() + 3 + line.encode_utf16().count();
    (long <= LONGEST).then_some(line)
}

/// The kinds of these files as Windows tells them apart: the ending of the name (`.txt`), and `.` for a name without one. None
/// when a folder is among them, which no app in a package opens, or more kinds than are looked up.
fn kinds(paths: &[String], is_folder: impl Fn(&str) -> bool) -> Option<Vec<String>> {
    let mut found: Vec<String> = Vec::new();
    for path in paths {
        let name = name_of(path);
        let kind = name.rfind('.').and_then(|at| name.get(at..)).unwrap_or(".").to_lowercase();
        if is_folder(path) {
            return None;
        }
        if !found.contains(&kind) {
            if found.len() >= MOST_KINDS {
                return None;
            }
            found.push(kind);
        }
    }
    (!found.is_empty()).then_some(found)
}

/// Whether there is a folder at this path. Only a disk of this computer is asked: a server could take long to answer, and what
/// is there is then taken for a file.
fn is_local_folder(path: &str) -> bool {
    places::remote_place(path).is_none() && std::fs::metadata(path).is_ok_and(|found| found.is_dir())
}

/// Windows' way to open files of this kind with the app in a package that has this identifier, when it is registered for them.
fn handler(kind: &str, aumid: &str) -> Option<IAssocHandler> {
    // SAFETY: COM calls with valid arguments; every interface is released when dropped, and the identifier's string is
    // freed by `take_pwstr`.
    unsafe {
        let list = SHAssocEnumHandlers(&HSTRING::from(kind), ASSOC_FILTER_NONE).ok()?;
        loop {
            let mut one: [Option<IAssocHandler>; 1] = [None];
            let mut fetched = 0u32;
            if list.Next(&mut one, Some(&mut fetched)).is_err() || fetched == 0 {
                return None;
            }
            let found = one[0].take()?;
            let id = found.cast::<IObjectWithAppUserModelID>().and_then(|app| app.GetAppID()).map(|id| take_pwstr(id)).unwrap_or_default();
            if id.eq_ignore_ascii_case(aumid) {
                return Some(found);
            }
        }
    }
}

/// The paths, with each shortcut on a disk of this computer replaced by what it points at: an app that is given `Letter.lnk`
/// would open the shortcut's own bytes. Reads the shortcuts; needs COM on the calling thread.
pub fn follow_shortcuts(mut paths: Vec<String>) -> Vec<String> {
    let shortcuts = paths.iter_mut().filter(|path| path.to_lowercase().ends_with(".lnk"));
    for path in shortcuts.take(MOST_SHORTCUTS) {
        if places::remote_place(path).is_none()
            && let Some(target) = catalog::shortcut_target(path).filter(|target| is_usable(target))
        {
            *path = target;
        }
    }
    paths
}

/// Whether the app can be given these files: for a program, that they fit on a command line; for an app in a package, that it is
/// registered for every kind among them. Needs COM on the calling thread; it asks Windows' list, which takes some milliseconds
/// for a kind.
pub fn takes(way: &Way, paths: &[String]) -> bool {
    if paths.is_empty() || !paths.iter().all(|path| is_usable(path)) {
        return false;
    }
    match way {
        Way::Program { file, arguments } => command_line(file, arguments, paths).is_some(),
        Way::Package { aumid } => kinds(paths, is_local_folder).is_some_and(|kinds| kinds.iter().all(|kind| handler(kind, aumid).is_some())),
    }
}

/// The files as the shell hands them around.
pub(crate) fn data_of(paths: &[String]) -> Result<IDataObject, u32> {
    let code = |error: windows::core::Error| win32_code(error.code().0);
    let lists = paths.iter().map(|path| ItemList::of(path)).collect::<Result<Vec<_>, u32>>()?;
    let pointers: Vec<_> = lists.iter().map(ItemList::as_ptr).collect();
    // SAFETY: the lists outlive the calls, which copy them.
    unsafe {
        let items = SHCreateShellItemArrayFromIDLists(&pointers).map_err(code)?;
        items.BindToHandler(None::<&IBindCtx>, &BHID_DataObject).map_err(code)
    }
}

/// Opens the files with the app. The error number when that could not be done; [`control::DECLINED`] when the person said no to
/// a question of Windows'. Waits for Windows, so it is for a thread that nobody waits for and that has taken COM
/// ([`crate::com::ComGuard::for_shell_execute`]).
pub fn open(way: &Way, paths: &[String]) -> Result<(), u32> {
    match way {
        Way::Program { file, arguments } => {
            let line = command_line(file, arguments, paths).ok_or(TOO_LONG)?;
            control::run_code(file, &line)
        }
        Way::Package { aumid } => {
            let kinds = kinds(paths, is_local_folder).ok_or(control::NO_ASSOCIATION)?;
            let found = kinds.first().and_then(|kind| handler(kind, aumid)).ok_or(control::NO_ASSOCIATION)?;
            let data = data_of(paths)?;
            // SAFETY: a COM call with a live data object.
            unsafe { found.Invoke(&data) }.map_err(|error| win32_code(error.code().0))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalog::Program;
    use crate::com::ComGuard;

    fn listed(id: &str, program: Option<(&str, &str)>) -> Entry {
        let program = program.map(|(file, arguments)| Program { file: file.into(), arguments: arguments.into() });
        Entry {
            id: id.into(),
            name: "Thing".into(),
            launch: format!("shell:AppsFolder\\{id}"),
            target: program.as_ref().map(|p| p.file.to_lowercase()),
            program,
            tool: false,
        }
    }

    fn strings(paths: &[&str]) -> Vec<String> {
        paths.iter().map(|p| (*p).to_owned()).collect()
    }

    // Which way -----------------------------------------------------------------------------------------

    #[test]
    fn a_program_in_the_list_is_given_files_after_its_shortcuts_arguments() {
        let entry = listed("Vendor.Editor", Some((r"C:\Apps\Editor.exe", "--new-window")));
        let expected = Way::Program { file: r"C:\Apps\Editor.exe".into(), arguments: "--new-window".into() };
        // Whether it runs, and from which file, changes nothing: the shortcut says how it is started.
        assert_eq!(way("Vendor.Editor", Some(&entry), None), Some(expected.clone()));
        assert_eq!(way("Vendor.Editor", Some(&entry), Some(r"C:\Apps\1.2\Editor.exe")), Some(expected));
    }

    #[test]
    fn a_program_that_is_not_in_the_list_is_given_files_by_the_file_it_runs_from() {
        let exe = r"d:\portable\tool.exe";
        assert_eq!(way(exe, None, Some(exe)), Some(Way::Program { file: exe.into(), arguments: String::new() }));
        assert_eq!(way("Vendor.Tool", None, None), None, "nothing is known of where it is");
    }

    #[test]
    fn an_app_in_a_package_is_opened_by_windows() {
        let id = "Vendor.Notes_8wekyb3d8bbwe!App";
        let expected = Some(Way::Package { aumid: id.into() });
        assert_eq!(way(id, Some(&listed(id, None)), None), expected);
        // Running or not, listed or not: the file it runs from may not be started directly.
        assert_eq!(way(id, None, Some(r"C:\Program Files\WindowsApps\Vendor.Notes\Notes.exe")), expected);
        // Only what looks like such an identifier is taken for one.
        assert!(is_packaged(id));
        for other in ["Vendor.App", "What!Ever", r"C:\a_b!c\tool.exe", "a_b!", "!App", ""] {
            assert!(!is_packaged(other), "{other}");
        }
    }

    #[test]
    fn what_a_list_entry_that_is_no_program_stands_for_is_not_given_files() {
        assert_eq!(way("Vendor.Script", Some(&listed("Vendor.Script", None)), Some(r"C:\Windows\System32\wscript.exe")), None);
        assert_eq!(way("Vendor.Script", Some(&listed("Vendor.Script", None)), Some(r"C:\Apps\host.exe")), None);
    }

    #[test]
    fn the_file_manager_is_not_given_files() {
        for id in ["Microsoft.Windows.Explorer", r"c:\windows\explorer.exe"] {
            assert_eq!(way(id, Some(&listed(id, Some((r"C:\Windows\explorer.exe", "")))), Some(r"C:\Windows\explorer.exe")), None);
        }
    }

    #[test]
    fn a_program_whose_command_line_is_a_language_is_never_given_a_path() {
        for name in NOT_GIVEN_PATHS {
            assert_eq!(name, name.to_lowercase(), "the list is compared in lower case");
            let file = format!(r"C:\Windows\System32\{}", name.to_uppercase());
            assert_eq!(way("Vendor.Shell", Some(&listed("Vendor.Shell", Some((&file, "")))), None), None, "{name}");
            assert_eq!(way(&file, None, Some(&file)), None, "{name}");
        }
        // Processes of Windows', and what is no program at all.
        assert!(!takes_paths(r"C:\Windows\System32\svchost.exe"));
        assert!(!takes_paths(r"C:\Tools\run.bat") && !takes_paths(r"C:\Tools\tool") && !takes_paths(""));
        // A program that only sounds like one of them is given files.
        assert!(takes_paths(r"C:\Apps\mycmd.exe") && takes_paths(r"C:\Apps\Notepad++.EXE"));
    }

    // The command line -----------------------------------------------------------------------------------

    #[test]
    fn a_path_is_used_only_when_it_can_mean_nothing_else() {
        for good in [r"C:\a.txt", r"z:\", r"\\server\share\a.txt", r"\\?\C:\a very long one\a.txt", r"C:\it's & 100% ^(a);.txt", "C:\\日本\\é.txt"] {
            assert!(is_usable(good), "{good}");
        }
        for bad in [
            "",
            "a.txt",
            "/c",
            "-x",
            r"\a.txt",
            "C:a.txt",
            "C:/a.txt",
            r"\\.\PhysicalDrive0",
            r"\\",
            r"\\\x",
            "C:\\a\" --evil \".txt",
            "C:\\a\nb.txt",
            "C:\\a\0b.txt",
            r"1:\a.txt",
            "https://example.com/a.txt",
        ] {
            assert!(!is_usable(bad), "{bad:?}");
        }
    }

    #[test]
    fn each_path_is_one_argument_whatever_is_in_its_name() {
        let line = command_line(r"C:\t.exe", "", &strings(&[r"C:\two words.txt", r"D:\", r"\\nas\share\x; del y.txt"]));
        assert_eq!(line.as_deref(), Some(r#""C:\two words.txt" "D:\\" "\\nas\share\x; del y.txt""#));
        // After the shortcut's own arguments, which are left as they are.
        let line = command_line(r"C:\t.exe", r#"  --profile "Mine" "#, &strings(&[r"C:\a.txt"]));
        assert_eq!(line.as_deref(), Some(r#"--profile "Mine" "C:\a.txt""#));
        // One that cannot be used spoils it all: opening some of what was dropped would look like the rest had been opened too.
        assert_eq!(command_line(r"C:\t.exe", "", &strings(&[r"C:\a.txt", "b.txt"])), None);
    }

    /// How programs built with Microsoft's tools read their command line, by Windows' own function for it.
    fn read_back(line: &str) -> Vec<String> {
        use windows::Win32::UI::Shell::CommandLineToArgvW;
        let mut count = 0;
        // SAFETY: a valid wide string; the block that comes back holds `count` strings and is left to the end of the test process.
        unsafe {
            let all = CommandLineToArgvW(&HSTRING::from(format!("t.exe {line}")), &mut count);
            assert!(!all.is_null());
            (1..count as usize).map(|i| (*all.add(i)).to_string().unwrap()).collect()
        }
    }

    #[test]
    fn a_program_reads_back_exactly_the_paths_it_was_given() {
        let paths = strings(&[r"C:\", r"C:\a b\", r"\\nas\share\", r"C:\back\\slash\\", r"C:\100% & more ^ (x);.txt", "C:\\日本 語\\é.txt", r"C:\-x.txt"]);
        let line = command_line(r"C:\t.exe", "", &paths).unwrap();
        assert_eq!(read_back(&line), paths);
        let line = command_line(r"C:\t.exe", "--one two", &paths).unwrap();
        assert_eq!(read_back(&line)[..2], ["--one", "two"]);
        assert_eq!(read_back(&line)[2..], paths[..]);
    }

    #[test]
    fn more_than_a_command_line_holds_is_refused_and_not_cut() {
        let many: Vec<String> = (0..900).map(|i| format!(r"C:\some folder\file {i:06}.txt")).collect();
        let line = command_line(r"C:\t.exe", "", &many).expect("some nine hundred files fit");
        assert!(line.len() > 25_000);
        let too_many: Vec<String> = (0..1100).map(|i| format!(r"C:\some folder\file {i:06}.txt")).collect();
        assert_eq!(command_line(r"C:\t.exe", "", &too_many), None);
        // Counted as Windows counts: a letter that takes three bytes here is one there.
        let wide = vec![format!(r"C:\{}", "日".repeat(20_000))];
        assert!(command_line(r"C:\t.exe", "", &wide).is_some());
        // The program's own path counts too.
        assert_eq!(command_line(&format!(r"C:\{}\t.exe", "x".repeat(20_000)), "", &wide), None);
    }

    // Kinds ----------------------------------------------------------------------------------------------

    #[test]
    fn files_are_told_apart_by_the_ending_of_their_names() {
        let none = |_: &str| false;
        let some = strings(&[r"C:\a.TXT", r"C:\b.txt", r"C:\dir.d\noending", r"C:\.gitignore", r"C:\x.tar.gz"]);
        assert_eq!(kinds(&some, none), Some(strings(&[".txt", ".", ".gitignore", ".gz"])));
        assert_eq!(kinds(&[], none), None);
        // A folder among them: no app in a package opens one.
        assert_eq!(kinds(&strings(&[r"C:\a.txt", r"C:\photos"]), |path| path.ends_with("photos")), None);
        // As many kinds as are looked up, and one more.
        let several = |n: usize| (0..n).map(|i| format!(r"C:\f.k{i}")).collect::<Vec<_>>();
        assert_eq!(kinds(&several(MOST_KINDS), none).map(|k| k.len()), Some(MOST_KINDS));
        assert_eq!(kinds(&several(MOST_KINDS + 1), none), None);
    }

    // With Windows -----------------------------------------------------------------------------------------

    /// A folder of the test's own, spelled as the Shell spells it: see `written_out`.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("wowos-open-with-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::util::written_out(&dir)
    }

    #[test]
    fn an_app_that_is_not_registered_for_a_kind_is_not_given_it() {
        let _com = ComGuard::apartment();
        let paths = strings(&[r"C:\a.txt"]);
        let made_up = Way::Package { aumid: "Nobody.Has.This_0000000000000!App".into() };
        assert!(!takes(&made_up, &paths));
        assert_eq!(open(&made_up, &paths), Err(control::NO_ASSOCIATION), "and nothing was opened");
        // A program takes whatever fits, and nothing when there is nothing.
        let program = Way::Program { file: r"C:\t.exe".into(), arguments: String::new() };
        assert!(takes(&program, &paths));
        assert!(!takes(&program, &[]) && !takes(&program, &strings(&["a.txt"])));
    }

    #[test]
    fn a_program_that_is_not_there_is_an_error_and_not_a_box() {
        let _com = ComGuard::for_shell_execute();
        let gone = Way::Program { file: r"C:\wowos no such folder\t.exe".into(), arguments: String::new() };
        let code = open(&gone, &strings(&[r"C:\a.txt"])).expect_err("there is no such program");
        assert!(matches!(code, 2 | 3), "{code}");
        let long = vec![format!(r"C:\{}.txt", "x".repeat(LONGEST))];
        assert_eq!(open(&gone, &long), Err(TOO_LONG));
    }

    #[test]
    fn files_from_two_folders_are_handed_around_together() {
        let _com = ComGuard::apartment();
        let dir = scratch("data");
        let paths: Vec<String> = ["one", "two"]
            .iter()
            .map(|sub| {
                let file = dir.join(sub).join("words.txt");
                std::fs::create_dir_all(file.parent().unwrap()).unwrap();
                std::fs::write(&file, b"x").unwrap();
                file.to_string_lossy().into_owned()
            })
            .collect();
        let data = data_of(&paths).expect("both are there");
        assert_eq!(crate::drops::read(&data).paths, paths);
        // One that is not there spoils it, as on a command line.
        assert!(data_of(&[paths[0].clone(), dir.join("gone.txt").to_string_lossy().into_owned()]).is_err());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_shortcut_stands_for_what_it_points_at() {
        use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile};
        use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
        let _com = ComGuard::apartment();
        let dir = scratch("links");
        let (file, link) = (dir.join("letter.txt"), dir.join("Letter.LNK"));
        std::fs::write(&file, b"x").unwrap();
        // SAFETY: COM calls with valid arguments.
        unsafe {
            let shortcut: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            shortcut.SetPath(&HSTRING::from(file.as_os_str())).unwrap();
            shortcut.cast::<IPersistFile>().unwrap().Save(&HSTRING::from(link.as_os_str()), true).unwrap();
        }
        let text = |path: &std::path::Path| path.to_string_lossy().into_owned();
        let not_one = dir.join("broken.lnk");
        std::fs::write(&not_one, b"not a shortcut").unwrap();
        let followed = follow_shortcuts(vec![text(&link), text(&file), text(&not_one), r"\\wowos-no-such-server\s\x.lnk".into()]);
        let real = |path: &str| std::fs::canonicalize(path).unwrap();
        assert_eq!(real(&followed[0]), real(&text(&file)));
        assert_eq!(followed[1..], [text(&file), text(&not_one), r"\\wowos-no-such-server\s\x.lnk".into()], "the rest is as it was");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
