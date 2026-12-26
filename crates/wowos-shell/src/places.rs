//! Places: where a path lives, as far as waiting goes.
//!
//! A program or a file on a network server, or on a drive that is a network drive, can be a long
//! way from answering: Windows waits for the server for tens of seconds and the call cannot be
//! cancelled. What matters for that is not the file but the machine behind it, so the code that
//! has to ask about many paths (icons, names, the check before a file is opened) first asks which
//! PLACE a path is on, remembers that the place did not answer, and does not ask about the next path
//! of the same place until it is time to try again.
//!
//! A network path's place is its server (`\\host`): it is the server that stops answering, whatever
//! the share. A drive path's place is the drive (`x:`). A fixed local drive is never a place that
//! may not answer: a slow moment of the system disk must not blank every picture.
//!
//! Nothing here indexes a string by byte position. A path is whatever a page, a shortcut or a
//! process gave, and cutting text in the middle of a letter is a panic that ends the program.

use windows::Win32::Foundation::GetLastError;
use windows::Win32::Storage::FileSystem::{GetDriveTypeW, GetFileAttributesW, INVALID_FILE_ATTRIBUTES};
use windows::core::HSTRING;

/// How Windows classes a drive, as far as waiting goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DriveClass {
    /// A disk of this machine: it answers at once.
    Local,
    /// A network drive, a letter that is not defined, or a type nobody knows: asking about it may wait.
    MayNotAnswer,
}

/// What a path is on, once its spelling has been read.
#[derive(Debug, PartialEq, Eq)]
enum Parsed {
    /// A drive letter, lower case.
    Drive(char),
    /// A network path: the host as written (lower case, no trailing dots or spaces), and the share
    /// when there is one.
    Network { host: String, share: Option<String> },
}

/// The hosts whose shares are machines of their own: each distribution of Windows' Linux layer is its
/// own virtual machine, which can be stopped while the next one runs.
fn is_machine_host(host: &str) -> bool {
    host == "wsl.localhost" || host == "wsl$"
}

/// `text` without `prefix` when it starts with it in any letter case. Never cuts inside a letter:
/// when the length of the prefix does not land on a letter boundary the text does not start with it.
fn strip_prefix_ignore_case<'a>(text: &'a str, prefix: &str) -> Option<&'a str> {
    let head = text.get(..prefix.len())?;
    if head.eq_ignore_ascii_case(prefix) { text.get(prefix.len()..) } else { None }
}

/// The part of a name that Windows ignores at its end.
fn trim_host(host: &str) -> &str {
    host.trim_end_matches(['.', ' '])
}

/// The drive of a path of the form `x:` followed by anything. One ASCII letter only: `1:`, `é:` and
/// `日:` are not drives.
fn drive_of(text: &str) -> Option<char> {
    let mut chars = text.chars();
    let (first, second) = (chars.next()?, chars.next()?);
    (first.is_ascii_alphabetic() && second == ':').then(|| first.to_ascii_lowercase())
}

/// The part of a `\\?\UNC\` or `\\.\UNC\` path after the word UNC: `server\share\...`. Here a slash is
/// no separator, so a host or a share that holds one is no path.
fn parse_device_unc(after: &str) -> Option<Parsed> {
    let (host, tail) = match after.split_once('\\') {
        Some((host, tail)) => (host, Some(tail)),
        None => (after, None),
    };
    let host = trim_host(host);
    if host.is_empty() || host.contains('/') {
        return None;
    }
    let share = match tail {
        None | Some("") => None,
        Some(tail) => {
            let share = tail.split('\\').next().unwrap_or("");
            if share.is_empty() || share.contains('/') {
                return None;
            }
            Some(share.to_lowercase())
        }
    };
    Some(Parsed::Network { host: host.to_lowercase(), share })
}

/// What follows `\\?\` (`question`) or `\\.\`: the long spelling of a network path, and, for `\\?\`
/// only, of a drive. Every other form (a device, a pipe, a volume name, `\\.\Z:`) is no path of a place.
fn parse_device(rest: &str, question: bool) -> Option<Parsed> {
    if rest.eq_ignore_ascii_case("unc") {
        return None;
    }
    if let Some(after) = strip_prefix_ignore_case(rest, "UNC\\") {
        return parse_device_unc(after);
    }
    if question {
        let mut chars = rest.chars();
        if let (Some(letter), Some(':'), None | Some('\\')) = (chars.next(), chars.next(), chars.next())
            && letter.is_ascii_alphabetic()
        {
            return Some(Parsed::Drive(letter.to_ascii_lowercase()));
        }
    }
    None
}

/// What follows the two leading backslashes of an ordinary network path. Every slash was made a
/// backslash before, and after the host a run of separators counts as one.
fn parse_network(rest: &str) -> Option<Parsed> {
    let (host, tail) = match rest.split_once('\\') {
        Some((host, tail)) => (host, Some(tail)),
        None => (rest, None),
    };
    let host = trim_host(host);
    if host.is_empty() {
        return None;
    }
    let share = tail
        .and_then(|tail| tail.trim_start_matches('\\').split('\\').next())
        .filter(|share| !share.is_empty())
        .map(str::to_lowercase);
    Some(Parsed::Network { host: host.to_lowercase(), share })
}

/// Reads the spelling of a path. None for anything that is not a drive path or a network path.
fn parse(path: &str) -> Option<Parsed> {
    // A NUL ends the name as far as Windows reads it: what follows it is not what would be asked.
    if path.is_empty() || path.contains('\0') {
        return None;
    }
    // Windows does not take a forward slash as a separator in the two long forms.
    let text = if path.starts_with(r"\\?\") || path.starts_with(r"\\.\") { path.to_owned() } else { path.replace('/', "\\") };
    if let Some(rest) = text.strip_prefix(r"\\") {
        let mut chars = rest.chars();
        let device = matches!(chars.next(), Some('?' | '.')) && matches!(chars.next(), None | Some('\\'));
        if device {
            let question = rest.starts_with('?');
            // Both prefix characters and the separator are one byte long.
            return parse_device(rest.get(2..).unwrap_or(""), question);
        }
        return parse_network(rest);
    }
    drive_of(&text).map(Parsed::Drive)
}

/// The place of a path as far as waiting goes. A network path: its SERVER, `\\host` (it is the server
/// that stops answering, whatever the share), except under the Linux layer's hosts, where each
/// distribution is a machine of its own: `\\wsl.localhost\<name>`. A drive path: `x:`. Lower case.
/// None for anything else (an app identifier, a relative path, an address with a scheme, nothing).
pub fn place_of(path: &str) -> Option<String> {
    match parse(path)? {
        Parsed::Drive(letter) => Some(format!("{letter}:")),
        Parsed::Network { host, share } => match share {
            Some(share) if is_machine_host(&host) => Some(format!(r"\\{host}\{share}")),
            _ => Some(format!(r"\\{host}")),
        },
    }
}

/// The root to ask whether the place answers: `\\host\share\` for a network path, `x:\` for a drive
/// path. Lower case. None when there is no such root (no share part, not such a path).
pub fn root_of(path: &str) -> Option<String> {
    match parse(path)? {
        Parsed::Drive(letter) => Some(format!(r"{letter}:\")),
        Parsed::Network { host, share } => share.map(|share| format!(r"\\{host}\{share}\")),
    }
}

/// Whether a place is a network place (`\\host`), as against a drive (`x:`).
pub fn is_network(place: &str) -> bool {
    place.starts_with(r"\\")
}

/// The letter of a drive place (`x:`), when it is one.
pub fn drive_letter(place: &str) -> Option<char> {
    let mut chars = place.chars();
    let letter = chars.next()?;
    (chars.next() == Some(':') && chars.next().is_none() && letter.is_ascii_alphabetic()).then(|| letter.to_ascii_lowercase())
}

/// Pure: the drive types fixed (3), removable (2), CD (5) and RAM disk (6) are Local; every other
/// number (unknown 0, no root 1, network 4, anything new) MayNotAnswer. The numbers are Windows'
/// `DRIVE_*` values, written out because the header that names them is not one of the enabled ones.
pub fn class_of_type(drive_type: u32) -> DriveClass {
    match drive_type {
        2 | 3 | 5 | 6 => DriveClass::Local,
        _ => DriveClass::MayNotAnswer,
    }
}

/// `GetDriveTypeW` on `X:\`. A letter that is not a letter is 1 ("no root"), as Windows says it of
/// a drive that is not there.
fn drive_type(letter: char) -> u32 {
    if !letter.is_ascii_alphabetic() {
        return 1;
    }
    let root = HSTRING::from(format!(r"{}:\", letter.to_ascii_uppercase()));
    // SAFETY: `root` is a valid, NUL-ended wide string that lives until after the call. It is a drive
    // root and never a network one, so Windows answers from what it knows of the drive letters.
    unsafe { GetDriveTypeW(&root) }
}

/// Asks Windows how a drive letter is classed (`GetDriveTypeW` on `X:\`, with a drive letter only,
/// never a network root). A letter that does not exist, and a drive Windows cannot name, may not
/// answer. Never call it under a lock that the interface's thread takes.
pub fn drive_class(letter: char) -> DriveClass {
    class_of_type(drive_type(letter))
}

/// The place of `path` if it is one that can stop answering: a network path always; a drive path
/// when `drive_class` says so. Asks Windows for a drive letter.
pub fn remote_place(path: &str) -> Option<String> {
    remote_place_with(path, |letter| Some(drive_class(letter)))
}

/// The same without asking Windows: `class` answers for a drive letter (tests give their own; the
/// icon server gives its remembered answers, and None for a letter it has not asked about, which
/// is then no place that may not answer).
pub fn remote_place_with(path: &str, class: impl Fn(char) -> Option<DriveClass>) -> Option<String> {
    let place = place_of(path)?;
    match drive_letter(&place) {
        None => Some(place),
        Some(letter) => (class(letter)? == DriveClass::MayNotAnswer).then_some(place),
    }
}

/// Pure: what an error code of the question "does this root answer" means. TRUE for the codes that
/// say the server spoke: 2 (not found), 5 (access denied), 65 (network access denied), 1219
/// (credentials conflict), 1326 (logon failure), 1327 to 1331 (account restrictions), and 67 (the
/// share name is not there) when the root is a `\\host\share\` root: a share that was removed, or one
/// this person may not open, is not a dead server. For an `x:\` root 67 means the drive is gone.
/// Any other code: FALSE.
pub fn answers_from(code: u32, network_root: bool) -> bool {
    match code {
        2 | 5 | 65 | 1219 | 1326 | 1327..=1331 => true,
        67 => network_root,
        _ => false,
    }
}

/// Whether the place of the path answers now. Can wait as long as the network does: only ever on a
/// thread that nobody waits for, and never under a lock. TRUE when there is no root to ask about.
pub fn answers(path: &str) -> bool {
    let Some(root) = root_of(path) else { return true };
    let network_root = root.starts_with(r"\\");
    let wide = HSTRING::from(root);
    // SAFETY: `wide` is a valid, NUL-ended wide string that lives until after both calls. The last error
    // is read at once, before anything else can be dropped or called on this thread.
    let (attributes, code) = unsafe {
        let attributes = GetFileAttributesW(&wide);
        (attributes, GetLastError().0)
    };
    attributes != INVALID_FILE_ATTRIBUTES || answers_from(code, network_root)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn place(path: &str) -> Option<String> {
        place_of(path)
    }

    fn root(path: &str) -> Option<String> {
        root_of(path)
    }

    #[test]
    fn a_network_path_is_its_server_and_its_root_is_the_share() {
        assert_eq!(place(r"\\server\share\dir\a.exe").as_deref(), Some(r"\\server"));
        assert_eq!(root(r"\\server\share\dir\a.exe").as_deref(), Some(r"\\server\share\"));
        // Case does not matter, and the answers are lower case.
        assert_eq!(place(r"\\SRV\Share\A.EXE").as_deref(), Some(r"\\srv"));
        assert_eq!(root(r"\\SRV\Share\A.EXE").as_deref(), Some(r"\\srv\share\"));
        assert_eq!(root(r"\\srv\share").as_deref(), Some(r"\\srv\share\"));
        assert_eq!(root(r"\\srv\share\").as_deref(), Some(r"\\srv\share\"));
    }

    #[test]
    fn a_server_with_no_share_is_a_place_with_no_root() {
        for path in [r"\\srv", r"\\srv\", r"\\srv\\", r"\\?\UNC\srv", r"\\?\UNC\srv\"] {
            assert_eq!(place(path).as_deref(), Some(r"\\srv"), "{path}");
            assert_eq!(root(path), None, "{path}");
        }
    }

    #[test]
    fn three_shares_of_one_server_are_one_place() {
        let places: Vec<_> = [r"\\nas\music\a.exe", r"\\NAS\video\b.exe", r"\\nas\apps\c.exe"].iter().map(|p| place(p)).collect();
        assert!(places.iter().all(|p| p.as_deref() == Some(r"\\nas")));
    }

    #[test]
    fn no_server_is_no_place() {
        for path in [r"\\", r"\\\share\x", r"\\ \share\x", r"\\. \share\x", r"\\?\UNC\", r"\\?\UNC", r"\\?\UNC\\share\x"] {
            assert_eq!(place(path), None, "{path}");
            assert_eq!(root(path), None, "{path}");
        }
    }

    #[test]
    fn forward_slashes_and_repeated_separators_are_read_as_windows_reads_them() {
        for path in ["//srv/share/a.exe", r"\\srv/share\a.exe", r"\\srv\\share\a.exe", r"\\srv\\\share\a.exe", "//srv//share"] {
            assert_eq!(place(path).as_deref(), Some(r"\\srv"), "{path}");
            assert_eq!(root(path).as_deref(), Some(r"\\srv\share\"), "{path}");
        }
        for (path, letter) in [("z:/tools/a.exe", "z:"), ("Z:\\tools/a.exe", "z:")] {
            assert_eq!(place(path).as_deref(), Some(letter), "{path}");
        }
    }

    #[test]
    fn trailing_dots_and_spaces_are_cut_from_the_host_so_that_it_is_one_place() {
        for path in [r"\\srv.\share\a.exe", r"\\srv. .\share\a.exe", r"\\srv \share\a.exe", r"\\SRV...\share\a.exe"] {
            assert_eq!(place(path).as_deref(), Some(r"\\srv"), "{path}");
        }
        // Only the end: a dot inside a name is part of it.
        assert_eq!(place(r"\\a.b.c\share\x").as_deref(), Some(r"\\a.b.c"));
    }

    #[test]
    fn the_long_spellings_of_a_network_path() {
        for path in [r"\\?\UNC\srv\share\a.exe", r"\\.\UNC\srv\share\a.exe", r"\\?\unc\SRV\Share\a.exe", r"\\?\Unc\srv\share"] {
            assert_eq!(place(path).as_deref(), Some(r"\\srv"), "{path}");
            assert_eq!(root(path).as_deref(), Some(r"\\srv\share\"), "{path}");
        }
        // In these forms a slash is not a separator: a host or share that holds one is nothing.
        for path in [r"\\?\UNC\srv/share\a.exe", r"\\?\UNC\srv\sh/are\a.exe", r"\\.\UNC\srv/x"] {
            assert_eq!(place(path), None, "{path}");
        }
    }

    #[test]
    fn the_long_spelling_of_a_drive_and_the_forms_that_are_no_place() {
        for path in [r"\\?\Z:\a.exe", r"\\?\z:", r"\\?\Z:"] {
            assert_eq!(place(path).as_deref(), Some("z:"), "{path}");
            assert_eq!(root(path).as_deref(), Some(r"z:\"), "{path}");
        }
        for path in [
            r"\\.\Z:",
            r"\\.\Z:\a.exe",
            r"\\.\pipe\x",
            r"\\.\COM1",
            r"\\?\Volume{1234-5678}\x",
            r"\\?\GLOBALROOT\Device\x\y",
            r"\\?\BootPartition\x",
            r"\\?\Z:name",
            r"\\?\",
            r"\\?",
            r"\\.",
        ] {
            assert_eq!(place(path), None, "{path}");
            assert_eq!(root(path), None, "{path}");
        }
    }

    #[test]
    fn a_drive_path_is_a_letter_a_colon_and_anything() {
        for path in [r"Z:\tools\a.exe", "z:/tools/a.exe", "Z:", "Z:name", r"Z:tools\a.exe", r"c:\"] {
            let letter = path.chars().next().map(|c| c.to_ascii_lowercase()).unwrap();
            assert_eq!(place(path), Some(format!("{letter}:")), "{path}");
            assert_eq!(root(path), Some(format!(r"{letter}:\")), "{path}");
        }
    }

    #[test]
    fn what_is_not_a_drive_path() {
        for path in ["Z", r"z\a.exe", "1:\\x", "é:\\x", "日:\\x", ":files", "x"] {
            assert_eq!(place(path), None, "{path}");
        }
    }

    #[test]
    fn identifiers_relative_paths_and_addresses_are_no_place() {
        for key in [
            "",
            "pid:123",
            "ext:pdf",
            "ext:",
            ":files",
            "folder",
            "Some.App.Id",
            r"Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
            r"tools\a.exe",
            r"\tools\a.exe",
            r"\??\Z:\x",
            "https://example.com/a",
            "file:///C:/x.exe",
            r"shell:AppsFolder\Some.App",
            "mailto:x",
        ] {
            assert_eq!(place(key), None, "{key:?}");
            assert_eq!(root(key), None, "{key:?}");
        }
    }

    #[test]
    fn a_name_that_holds_a_nul_is_no_place() {
        assert_eq!(place("\\\\srv\\share\\a\0b.exe"), None);
        assert_eq!(place("c:\\a\0"), None);
    }

    #[test]
    fn web_folders_loopback_and_numbers_are_hosts_like_any_other() {
        assert_eq!(place(r"\\server@SSL\DavWWWRoot\a.exe").as_deref(), Some(r"\\server@ssl"));
        assert_eq!(root(r"\\server@SSL\DavWWWRoot\a.exe").as_deref(), Some(r"\\server@ssl\davwwwroot\"));
        assert_eq!(place(r"\\server@SSL@8443\DavWWWRoot\a.exe").as_deref(), Some(r"\\server@ssl@8443"));
        assert_eq!(place(r"\\localhost\c$\a.exe").as_deref(), Some(r"\\localhost"));
        assert_eq!(root(r"\\localhost\c$\a.exe").as_deref(), Some(r"\\localhost\c$\"));
        assert_eq!(place(r"\\127.0.0.1\c$\x").as_deref(), Some(r"\\127.0.0.1"));
        // The colons of an address in brackets do not make it a drive.
        assert_eq!(place(r"\\[fe80::1]\share\a.exe").as_deref(), Some(r"\\[fe80::1]"));
    }

    #[test]
    fn each_linux_distribution_is_a_place_of_its_own() {
        assert_eq!(place(r"\\wsl.localhost\Ubuntu\home\u\a").as_deref(), Some(r"\\wsl.localhost\ubuntu"));
        assert_eq!(root(r"\\wsl.localhost\Ubuntu\home\u\a").as_deref(), Some(r"\\wsl.localhost\ubuntu\"));
        assert_eq!(place(r"\\wsl$\Debian\x").as_deref(), Some(r"\\wsl$\debian"));
        assert_ne!(place(r"\\wsl$\Debian\x"), place(r"\\wsl$\Ubuntu\x"));
        assert_eq!(place(r"\\WSL.LOCALHOST").as_deref(), Some(r"\\wsl.localhost"));
        assert_eq!(root(r"\\wsl.localhost"), None);
        // Another host with a share of that name is an ordinary server.
        assert_eq!(place(r"\\nas\wsl$\x").as_deref(), Some(r"\\nas"));
    }

    #[test]
    fn letters_of_more_than_one_byte_in_every_position_do_not_panic() {
        // A cut by byte position in any of these would land inside a letter.
        for path in [
            r"\\?\C:\日本語\a.exe",
            r"\\?\ÀÀ\x",
            r"\\?\AA€\x",
            r"\\?\UNC\€\x",
            r"\\サーバー\share\x",
            "日:\\x",
            r"\\?\UN€\x",
            r"\\?\日",
            r"\\.\日本語",
            r"\\日\x",
            r"\\?\ÀUNC\x",
            r"\\?\€",
            r"€:\x",
            r"é",
            "\u{1F600}",
            "\\\\\u{1F600}\\x",
            r"\\?\UNC\srv\日本\x",
            r"\\ü-srv\share\x",
        ] {
            let _ = place_of(path);
            let _ = root_of(path);
            let _ = remote_place_with(path, |_| Some(DriveClass::MayNotAnswer));
        }
        assert_eq!(place(r"\\?\C:\日本語\a.exe").as_deref(), Some("c:"));
        assert_eq!(place(r"\\?\UNC\srv\日本\x").as_deref(), Some(r"\\srv"));
        assert_eq!(root(r"\\?\UNC\srv\日本\x").as_deref(), Some(r"\\srv\日本\"));
        assert_eq!(place(r"\\サーバー\share\x").as_deref(), Some(r"\\サーバー"));
        assert_eq!(place(r"\\ü-srv\share\x").as_deref(), Some(r"\\ü-srv"));
        assert_eq!(place(r"\\?\ÀÀ\x"), None);
        assert_eq!(place(r"\\?\AA€\x"), None);
        assert_eq!(place(r"\\?\UNC\€\x").as_deref(), Some(r"\\€"));
        assert_eq!(place("日:\\x"), None);
    }

    #[test]
    fn the_drive_types_that_answer_at_once() {
        for (number, class) in [
            (0, DriveClass::MayNotAnswer),
            (1, DriveClass::MayNotAnswer),
            (2, DriveClass::Local),
            (3, DriveClass::Local),
            (4, DriveClass::MayNotAnswer),
            (5, DriveClass::Local),
            (6, DriveClass::Local),
            (7, DriveClass::MayNotAnswer),
            (u32::MAX, DriveClass::MayNotAnswer),
        ] {
            assert_eq!(class_of_type(number), class, "{number}");
        }
    }

    #[test]
    fn a_drive_path_is_a_remote_place_only_when_its_class_says_so() {
        let class = |letter: char| match letter {
            'c' => Some(DriveClass::Local),
            'z' => Some(DriveClass::MayNotAnswer),
            _ => None,
        };
        assert_eq!(remote_place_with(r"C:\a.exe", class), None);
        assert_eq!(remote_place_with(r"z:\a.exe", class).as_deref(), Some("z:"));
        // A letter nobody asked about is not a place that may not answer, yet.
        assert_eq!(remote_place_with(r"Q:\a.exe", class), None);
        // A network path always is one, and the classes are not asked for it.
        assert_eq!(remote_place_with(r"\\nas\x\a.exe", |_| panic!("not for a network path")).as_deref(), Some(r"\\nas"));
        assert_eq!(remote_place_with("Some.App", |_| panic!("not for an identifier")), None);
    }

    #[test]
    fn the_helpers_that_tell_a_network_place_from_a_drive() {
        assert!(is_network(r"\\srv") && is_network(r"\\wsl$\x") && !is_network("z:"));
        assert_eq!(drive_letter("z:"), Some('z'));
        assert_eq!(drive_letter("Z:"), Some('z'));
        for place in [r"\\srv", "zz:", "z:\\", "z", "", "1:", "日:"] {
            assert_eq!(drive_letter(place), None, "{place:?}");
        }
    }

    #[test]
    fn what_the_error_of_the_question_means() {
        // The server spoke.
        for code in [2, 5, 65, 1219, 1326, 1327, 1328, 1329, 1330, 1331] {
            assert!(answers_from(code, true), "{code} for a share");
            assert!(answers_from(code, false), "{code} for a drive");
        }
        // The share name is not there: a removed share is not a dead server, a missing drive is gone.
        assert!(answers_from(67, true));
        assert!(!answers_from(67, false));
        // Everything else: not there.
        for code in [0, 1, 3, 15, 21, 53, 59, 64, 121, 1201, 1203, 1222, 1231, 1232, 1325, 1332, 2250, u32::MAX] {
            assert!(!answers_from(code, true), "{code} for a share");
            assert!(!answers_from(code, false), "{code} for a drive");
        }
    }

    #[test]
    fn a_path_with_no_root_has_nothing_to_ask_and_so_answers() {
        // None of these reaches Windows: there is no root.
        for path in ["", "Some.App.Id", r"\\srv", r"\\srv\", "pid:4", r"tools\a.exe"] {
            assert!(answers(path), "{path:?}");
        }
    }

    // Live: this machine only, never the network ----------------------------------------------------------

    /// A drive letter that this machine does not define (Windows says its type is 1), if there is one.
    fn undefined_letter() -> Option<char> {
        ('d'..='z').find(|letter| drive_type(*letter) == 1)
    }

    #[test]
    #[ignore = "asks Windows"]
    fn live_the_system_drive_is_local_and_answers() {
        assert_eq!(drive_class('c'), DriveClass::Local);
        assert_eq!(drive_class('C'), DriveClass::Local);
        assert!(answers(r"C:\x"));
        assert!(answers(r"c:\windows\system32\notepad.exe"));
        assert_eq!(remote_place(r"C:\x"), None);
    }

    #[test]
    #[ignore = "asks Windows"]
    fn live_a_letter_that_is_not_defined_may_not_answer_and_does_not_answer_within_a_second() {
        let letter = undefined_letter().expect("a letter this machine does not use");
        assert_eq!(drive_class(letter), DriveClass::MayNotAnswer);
        let began = std::time::Instant::now();
        let path = format!(r"{letter}:\wowos-test\a.exe");
        assert!(!answers(&path));
        assert!(began.elapsed() < std::time::Duration::from_secs(1), "took {:?}", began.elapsed());
        assert_eq!(remote_place(&path), Some(format!("{letter}:")));
    }

    #[test]
    #[ignore = "asks Windows"]
    fn live_a_character_that_is_not_a_letter_is_not_a_drive() {
        assert_eq!(drive_class('1'), DriveClass::MayNotAnswer);
        assert_eq!(drive_class('日'), DriveClass::MayNotAnswer);
    }
}
