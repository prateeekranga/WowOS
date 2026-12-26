//! Which app a window belongs to, and what that app is called.
//!
//! Windows groups windows by an "app user model id" when an app sets one, and by program file
//! otherwise. The dock follows the same rule so that it agrees with what people saw on the taskbar.

use std::ffi::c_void;
use std::mem::size_of;
use std::collections::{HashMap, HashSet};
use std::sync::{OnceLock, RwLock};

use windows::Win32::Foundation::{CloseHandle, ERROR_SUCCESS, HANDLE, HWND, PROPERTYKEY};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::System::Com::StructuredStorage::PropVariantToStringAlloc;
use windows::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, OpenProcessToken, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::Shell::{IShellItem, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};
use windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;
use windows::core::{GUID, HSTRING, PWSTR};

use crate::places;
use crate::util::{from_wide, take_pwstr};

/// `System.AppUserModel.ID`, the property an app sets on a window to say which app it belongs to.
const PKEY_APP_USER_MODEL_ID: PROPERTYKEY =
    PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };

/// What we know about the app behind a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Identity {
    /// The grouping key: the app user model id if there is one, else the lower-cased program path.
    pub id: String,
    pub aumid: Option<String>,
    /// Full path of the program, when it could be read.
    pub exe: Option<String>,
    pub pid: u32,
    /// The app runs with more rights than we have, so we cannot control its windows.
    pub elevated: bool,
}

/// What the installed-apps list says, which is what lets a window be matched to its app.
#[derive(Default)]
struct Known {
    /// The identifier of every listed app.
    listed: HashSet<String>,
    /// Program paths (lower-cased) that stand for one listed app's identifier. Many apps tell
    /// Windows who they are in a way only Windows itself can see; the list knows the answer.
    aliases: HashMap<String, String>,
}

static KNOWN: RwLock<Option<Known>> = RwLock::new(None);

/// Replaces what is known from the installed-apps list: the identifier of every listed app, and
/// the program paths that stand for one of them (see [`crate::catalog::aliases`]).
pub fn set_known(listed: impl IntoIterator<Item = String>, aliases: HashMap<String, String>) {
    if let Ok(mut slot) = KNOWN.write() {
        *slot = Some(Known { listed: listed.into_iter().collect(), aliases });
    }
}

/// Chooses the identifier for a window from what the window says, what its process says, and
/// the program it runs.
fn choose(window: Option<String>, process: Option<String>, exe: Option<&str>, known: Option<&Known>) -> Option<String> {
    let alias = || known?.aliases.get(&exe?.to_lowercase()).cloned();
    match window.or(process) {
        // The window names an app that Windows does not list, yet its program belongs to one
        // that is listed. It is one of that app's windows (a browser profile, say), not an app
        // of its own, so it joins the listed app instead of getting a second icon.
        Some(own) if known.is_some_and(|k| !k.listed.contains(&own)) => alias().or(Some(own)),
        Some(own) => Some(own),
        None => alias(),
    }
}

/// Works out which app owns a window.
pub fn identify(window: HWND) -> Identity {
    let mut pid = 0u32;
    // SAFETY: the out pointer is valid; a stale handle just yields 0.
    unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
    identity(pid, window_aumid(window))
}

/// Works out which app a process belongs to, for something that has no window of its own, such as sound.
pub fn identify_process(pid: u32) -> Identity {
    identity(pid, None)
}

/// The app of the process `pid`, one of whose windows says it belongs to `window`.
fn identity(pid: u32, window: Option<String>) -> Identity {
    let process = process_info(pid);
    let known = KNOWN.read().ok();
    let aumid = choose(window, process.aumid, process.exe.as_deref(), known.as_ref().and_then(|k| k.as_ref()));
    drop(known);
    let id = match (&aumid, &process.exe) {
        (Some(a), _) => a.clone(),
        (None, Some(exe)) => exe.to_lowercase(),
        // A process we cannot even look at. Its windows still belong together.
        (None, None) => format!("pid:{pid}"),
    };
    Identity { id, aumid, exe: process.exe, pid, elevated: process.elevated }
}

fn window_aumid(window: HWND) -> Option<String> {
    // SAFETY: COM calls with valid arguments; the returned string is freed by take_pwstr.
    unsafe {
        let store: IPropertyStore = SHGetPropertyStoreForWindow(window).ok()?;
        let value = store.GetValue(&PKEY_APP_USER_MODEL_ID).ok()?;
        let text = take_pwstr(PropVariantToStringAlloc(&value).ok()?);
        (!text.is_empty()).then_some(text)
    }
}

struct ProcessInfo {
    exe: Option<String>,
    aumid: Option<String>,
    elevated: bool,
}

/// A program that carries the windows of other things, or that Windows needs to keep running.
/// Its windows can be asked to close; the process itself is never ended on someone's say-so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Host {
    /// An ordinary program.
    No,
    /// The shell. File Explorer's windows live in the same process that draws the desktop.
    Shell,
    /// The program that draws the frame of every Store app, shared by all of them.
    StoreFrames,
    /// A Windows service or session process.
    System,
}

/// Whether a program file is a shell, a frame host or a Windows process, judged by its file name
/// alone (the folder and the capitals do not matter).
pub fn host_of(exe: &str) -> Host {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_ascii_lowercase();
    match name.as_str() {
        "explorer.exe" => Host::Shell,
        "applicationframehost.exe" => Host::StoreFrames,
        "csrss.exe" | "dwm.exe" | "winlogon.exe" | "wininit.exe" | "services.exe" | "lsass.exe" | "smss.exe"
        | "svchost.exe" | "sihost.exe" | "fontdrvhost.exe" | "taskhostw.exe" | "runtimebroker.exe"
        | "shellexperiencehost.exe" | "startmenuexperiencehost.exe" | "searchhost.exe" | "textinputhost.exe" => Host::System,
        _ => Host::No,
    }
}

/// The program file of a process, when Windows lets us look. Cheap: it asks for nothing else
/// (see [`process_info`], which also reads the package id and the token).
pub fn image_path(pid: u32) -> Option<String> {
    // SAFETY: the handle is closed before returning.
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let exe = image_of(process);
        let _ = CloseHandle(process);
        exe
    }
}

/// The program file of an open process. The handle needs `PROCESS_QUERY_LIMITED_INFORMATION`.
pub(crate) fn image_of(process: HANDLE) -> Option<String> {
    let mut path = [0u16; 1024];
    let mut len = path.len() as u32;
    // SAFETY: the buffer is as long as `len` says.
    unsafe { QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len) }
        .ok()
        .map(|_| String::from_utf16_lossy(&path[..(len as usize).min(path.len())]))
}

fn process_info(pid: u32) -> ProcessInfo {
    // SAFETY: the handle is closed before returning; buffers are as long as the lengths passed.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
            // Protected and system processes refuse even this much.
            return ProcessInfo { exe: None, aumid: None, elevated: !we_are_elevated() };
        };

        let exe = image_of(process);

        // Only packaged apps answer this; for everything else it reports "no application".
        let mut id = [0u16; 256];
        let mut id_len = id.len() as u32;
        let aumid = (GetApplicationUserModelId(process, &mut id_len, Some(PWSTR(id.as_mut_ptr()))) == ERROR_SUCCESS)
            .then(|| from_wide(&id))
            .filter(|s| !s.is_empty());

        let elevated = !we_are_elevated() && token_elevated(process).unwrap_or(true);
        let _ = CloseHandle(process);
        ProcessInfo { exe, aumid, elevated }
    }
}

/// Whether a process runs elevated. `None` when its token cannot be opened, which from a normal
/// process means it belongs to someone with more rights.
fn token_elevated(process: HANDLE) -> Option<bool> {
    // SAFETY: the token handle is closed before returning; the out buffer matches its length.
    unsafe {
        let mut token = HANDLE::default();
        OpenProcessToken(process, TOKEN_QUERY, &mut token).ok()?;
        let mut elevation = TOKEN_ELEVATION::default();
        let mut returned = 0u32;
        let result = GetTokenInformation(
            token,
            TokenElevation,
            Some(&mut elevation as *mut TOKEN_ELEVATION as *mut c_void),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut returned,
        );
        let _ = CloseHandle(token);
        result.ok()?;
        Some(elevation.TokenIsElevated != 0)
    }
}

fn we_are_elevated() -> bool {
    static ELEVATED: OnceLock<bool> = OnceLock::new();
    // SAFETY: GetCurrentProcess returns a pseudo handle that needs no closing.
    *ELEVATED.get_or_init(|| token_elevated(unsafe { GetCurrentProcess() }).unwrap_or(false))
}

/// The shell's name for an installed app, as shown in the Start menu.
pub fn apps_folder_name(aumid: &str) -> Option<String> {
    // SAFETY: COM calls with valid arguments; the returned string is freed by take_pwstr.
    unsafe {
        let item: IShellItem =
            SHCreateItemFromParsingName(&HSTRING::from(apps_folder_path(aumid)), None::<&IBindCtx>).ok()?;
        let name = take_pwstr(item.GetDisplayName(SIGDN_NORMALDISPLAY).ok()?);
        (!name.is_empty()).then_some(name)
    }
}

/// The address of an installed app in the shell's list of apps.
pub fn apps_folder_path(aumid: &str) -> String {
    format!("shell:AppsFolder\\{aumid}")
}

/// The description a program carries in its version information, such as "Notepad".
pub fn file_description(exe: &str) -> Option<String> {
    let path = HSTRING::from(exe);
    // SAFETY: the data buffer is as large as the size Windows asked for; the pointers that
    // VerQueryValueW hands back point into that buffer, which outlives their use.
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr() as *mut c_void).ok()?;

        // The languages the file has text for, each a (language, code page) pair.
        let mut languages: Vec<(u16, u16)> = Vec::new();
        let mut ptr: *mut c_void = std::ptr::null_mut();
        let mut len = 0u32;
        let found = VerQueryValueW(
            data.as_ptr() as *const c_void,
            &HSTRING::from("\\VarFileInfo\\Translation"),
            &mut ptr,
            &mut len,
        );
        if found.as_bool() && !ptr.is_null() {
            let pairs = std::slice::from_raw_parts(ptr as *const u16, len as usize / 2);
            languages.extend(pairs.chunks_exact(2).map(|p| (p[0], p[1])));
        }
        // Common fallbacks: US English in Unicode and in Latin-1, then language-neutral.
        languages.extend([(0x0409, 0x04b0), (0x0409, 0x04e4), (0x0000, 0x04b0)]);

        for (language, code_page) in languages {
            let key = HSTRING::from(format!("\\StringFileInfo\\{language:04x}{code_page:04x}\\FileDescription"));
            let mut ptr: *mut c_void = std::ptr::null_mut();
            let mut len = 0u32;
            if VerQueryValueW(data.as_ptr() as *const c_void, &key, &mut ptr, &mut len).as_bool() && !ptr.is_null() {
                let text = from_wide(std::slice::from_raw_parts(ptr as *const u16, len as usize));
                let text = text.trim();
                if !text.is_empty() {
                    return Some(text.to_string());
                }
            }
        }
        None
    }
}

/// The file name of a path without its folder and extension.
pub fn file_stem(path: &str) -> String {
    let name = path.rsplit(['\\', '/']).next().unwrap_or(path);
    match name.rsplit_once('.') {
        Some((stem, _)) if !stem.is_empty() => stem.to_string(),
        _ => name.to_string(),
    }
}

/// A name to show for an app, from the best source available.
///
/// A program on a network path, or on a drive that may not answer, is named by its file name
/// (`Vlc`, `Npp`) and its file is never opened: reading its version information waits for the
/// server as long as the network does, and this is called on threads that others wait for (the
/// dock's rebuild, the one that follows windows). So such a program has its file name for a name
/// also when its place is healthy, and also while it runs.
pub fn display_name(aumid: Option<&str>, exe: Option<&str>) -> Option<String> {
    display_name_with(aumid, exe, apps_folder_name, |exe| places::remote_place(exe).is_some(), file_description)
}

/// Pure: whether a program's own file is read for its name, given whether its place may not answer.
fn reads_file_for_name(remote: bool) -> bool {
    !remote
}

/// `display_name` with its three sources given: the name Windows lists an app under, whether the
/// place of a program file may not answer, and the description in a file's version information.
fn display_name_with(
    aumid: Option<&str>,
    exe: Option<&str>,
    listed_name: impl Fn(&str) -> Option<String>,
    remote: impl Fn(&str) -> bool,
    description: impl Fn(&str) -> Option<String>,
) -> Option<String> {
    if let Some(name) = aumid.and_then(listed_name) {
        return Some(name);
    }
    let exe = exe?;
    // The program's own description says "Windows Explorer"; Windows itself calls it this.
    if file_stem(exe).eq_ignore_ascii_case("explorer") {
        return Some("File Explorer".to_string());
    }
    let described = if reads_file_for_name(remote(exe)) { description(exe) } else { None };
    Some(described.unwrap_or_else(|| title_case(&file_stem(exe))))
}

/// "notepad" becomes "Notepad"; names that already have capitals are left alone.
pub fn title_case(stem: &str) -> String {
    if stem.chars().any(char::is_uppercase) {
        return stem.to_string();
    }
    let mut chars = stem.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
        None => String::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known() -> Known {
        Known {
            listed: ["Browser", "Browser._site_one", "Store.App_x!App"].into_iter().map(String::from).collect(),
            aliases: [(r"c:\apps\browser.exe".to_owned(), "Browser".to_owned())].into(),
        }
    }

    #[test]
    fn a_window_keeps_an_identifier_that_windows_lists() {
        let k = known();
        let exe = Some(r"C:\Apps\browser.exe");
        assert_eq!(choose(Some("Browser".into()), None, exe, Some(&k)).as_deref(), Some("Browser"));
        // A web app installed from the browser is listed, and stays an app of its own.
        assert_eq!(choose(Some("Browser._site_one".into()), None, exe, Some(&k)).as_deref(), Some("Browser._site_one"));
        assert_eq!(choose(None, Some("Store.App_x!App".into()), None, Some(&k)).as_deref(), Some("Store.App_x!App"));
    }

    #[test]
    fn an_unlisted_identifier_gives_way_to_the_app_its_program_belongs_to() {
        let k = known();
        let exe = Some(r"C:\Apps\browser.exe");
        assert_eq!(choose(Some("Browser.profile.Two".into()), None, exe, Some(&k)).as_deref(), Some("Browser"));
        // No listed app claims the program: the window's own word stands.
        assert_eq!(choose(Some("Tool.Private".into()), None, Some(r"c:\apps\tool.exe"), Some(&k)).as_deref(), Some("Tool.Private"));
        // A window that says nothing is known by its program, when a listed app claims it.
        assert_eq!(choose(None, None, exe, Some(&k)).as_deref(), Some("Browser"));
        assert_eq!(choose(None, None, Some(r"c:\apps\tool.exe"), Some(&k)), None);
    }

    #[test]
    fn before_the_list_is_read_windows_are_taken_at_their_word() {
        assert_eq!(choose(Some("Browser.profile.Two".into()), None, Some(r"c:\apps\browser.exe"), None).as_deref(), Some("Browser.profile.Two"));
        assert_eq!(choose(None, None, Some(r"c:\apps\browser.exe"), None), None);
    }

    #[test]
    fn file_stem_drops_folder_and_extension() {
        assert_eq!(file_stem(r"C:\Windows\System32\notepad.exe"), "notepad");
        assert_eq!(file_stem("C:/Tools/My.App.exe"), "My.App");
        assert_eq!(file_stem("plain"), "plain");
        assert_eq!(file_stem(r"C:\x\.hidden"), ".hidden");
    }

    #[test]
    fn title_case_only_touches_all_lowercase_names() {
        assert_eq!(title_case("notepad"), "Notepad");
        assert_eq!(title_case("WINWORD"), "WINWORD");
        assert_eq!(title_case("mspaint"), "Mspaint");
        assert_eq!(title_case("iTunes"), "iTunes");
    }

    #[test]
    fn the_shell_and_the_frame_host_are_known_by_file_name() {
        assert_eq!(host_of(r"C:\Windows\explorer.exe"), Host::Shell);
        assert_eq!(host_of("EXPLORER.EXE"), Host::Shell);
        assert_eq!(host_of("c:/windows/Explorer.exe"), Host::Shell);
        assert_eq!(host_of("x/applicationframehost.exe"), Host::StoreFrames);
        assert_eq!(host_of(r"C:\Windows\System32\ApplicationFrameHost.exe"), Host::StoreFrames);
    }

    #[test]
    fn windows_own_processes_are_system_hosts() {
        for name in [
            "SvcHost.exe", "csrss.exe", "dwm.exe", "winlogon.exe", "wininit.exe", "services.exe", "lsass.exe", "smss.exe",
            "sihost.exe", "fontdrvhost.exe", "taskhostw.exe", "RuntimeBroker.exe", "ShellExperienceHost.exe",
            "StartMenuExperienceHost.exe", "SearchHost.exe", "TextInputHost.exe",
        ] {
            assert_eq!(host_of(&format!(r"C:\Windows\System32\{name}")), Host::System, "{name}");
        }
    }

    #[test]
    fn other_programs_are_not_hosts() {
        assert_eq!(host_of(r"C:\Tools\notexplorer.exe"), Host::No);
        assert_eq!(host_of(r"C:\Tools\explorer.exe.bak"), Host::No);
        assert_eq!(host_of(r"C:\Windows\System32\notepad.exe"), Host::No);
        // A folder called like a host is not the host.
        assert_eq!(host_of(r"C:\explorer.exe\tool.exe"), Host::No);
        assert_eq!(host_of(""), Host::No);
        assert_eq!(host_of(r"C:\Tools\"), Host::No);
    }

    #[test]
    fn the_program_file_of_a_process_can_be_read() {
        let found = image_path(std::process::id()).expect("our own process can be looked at");
        let ours = std::env::current_exe().expect("the test program has a path");
        assert_eq!(file_stem(&found).to_lowercase(), file_stem(&ours.to_string_lossy()).to_lowercase());
        // Nothing runs as process 0 that a program may open.
        assert_eq!(image_path(0), None);
        assert_eq!(host_of(&found), Host::No);
    }

    /// A reader of version information that must not be asked.
    fn never_read(path: &str) -> Option<String> {
        panic!("the file {path:?} was read for its name")
    }

    #[test]
    fn a_program_on_a_network_path_is_named_by_its_file_name_and_its_file_is_not_read() {
        let name = display_name_with(None, Some(r"\\nas\apps\vlc.exe"), |_| None, |exe| places::remote_place(exe).is_some(), never_read);
        assert_eq!(name.as_deref(), Some("Vlc"));
        // The real function takes the same way: a network path needs no question to Windows.
        assert_eq!(display_name(None, Some(r"\\nas\apps\vlc.exe")).as_deref(), Some("Vlc"));
        assert_eq!(display_name(None, Some(r"\\wowos-stall-1\share\a.exe")).as_deref(), Some("A"));
        // Capitals the file name has are kept, as for any program.
        assert_eq!(display_name(None, Some(r"//nas/apps/WinMerge.exe")).as_deref(), Some("WinMerge"));
    }

    #[test]
    fn a_program_on_a_drive_that_may_not_answer_is_not_read_and_one_on_a_local_drive_is() {
        let class = |letter: char| match letter {
            'z' => Some(places::DriveClass::MayNotAnswer),
            _ => Some(places::DriveClass::Local),
        };
        let remote = |exe: &str| places::remote_place_with(exe, class).is_some();
        let described = |_: &str| Some("A free source code editor".to_string());
        assert_eq!(display_name_with(None, Some(r"z:\tools\npp.exe"), |_| None, remote, never_read).as_deref(), Some("Npp"));
        assert_eq!(display_name_with(None, Some(r"C:\tools\npp.exe"), |_| None, remote, described).as_deref(), Some("A free source code editor"));
        // A local program with no description is named by its file, as before.
        assert_eq!(display_name_with(None, Some(r"C:\tools\npp.exe"), |_| None, remote, |_| None).as_deref(), Some("Npp"));
    }

    #[test]
    fn the_listed_name_comes_first_and_the_file_manager_keeps_its_name() {
        let listed = |id: &str| (id == "Some.App").then(|| "Some App".to_string());
        assert_eq!(display_name_with(Some("Some.App"), Some(r"\\nas\x\a.exe"), listed, |_| true, never_read).as_deref(), Some("Some App"));
        // An id that is no app of the list falls back to the program.
        assert_eq!(display_name_with(Some("Other"), Some(r"\\nas\x\a.exe"), listed, |_| true, never_read).as_deref(), Some("A"));
        assert_eq!(display_name_with(None, Some(r"\\nas\x\explorer.exe"), listed, |_| true, never_read).as_deref(), Some("File Explorer"));
        assert_eq!(display_name_with(None, None, listed, |_| true, never_read), None);
    }

    #[test]
    fn only_a_place_that_may_not_answer_keeps_a_file_unread() {
        assert!(reads_file_for_name(false));
        assert!(!reads_file_for_name(true));
    }

    #[test]
    fn apps_folder_path_is_a_shell_address() {
        assert_eq!(apps_folder_path("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"), r"shell:AppsFolder\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App");
    }
}
