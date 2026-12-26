//! The apps installed on this computer, as Windows lists them, and the apps pinned to the taskbar.
//!
//! Ids here follow the same rule as [`crate::apps::identify`], so an app found in this list and
//! the same app seen running are one item in the dock, not two.

use std::collections::HashMap;

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Shell::{
    BHID_EnumItems, FOLDERID_AppsFolder, IEnumShellItems, IShellItem, IShellItem2, KF_FLAG_DEFAULT, SHCreateItemFromParsingName,
    SHGetKnownFolderItem, SIGDN, SIGDN_NORMALDISPLAY, SIGDN_PARENTRELATIVEPARSING,
};
use windows::core::{GUID, HSTRING, Interface};

use crate::apps::{Host, apps_folder_path, host_of};
use crate::util::take_pwstr;

/// `System.Link.TargetParsingPath`: where a shortcut points.
const PKEY_LINK_TARGET: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0xb9b4b3fc_2b51_4a42_b5d8_324146afcf25), pid: 2 };
/// `System.Link.Arguments`: what a shortcut gives the program it starts.
const PKEY_LINK_ARGUMENTS: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x436f2667_14e2_4feb_b30a_146c53b5b674), pid: 100 };
/// `System.AppUserModel.ID`.
const PKEY_APP_ID: PROPERTYKEY = PROPERTYKEY { fmtid: GUID::from_u128(0x9f4c2855_9f79_4b39_a8d0_e1d42de1d5f3), pid: 5 };

/// The program a shortcut starts and what it gives it, both as they are written there: an argument can mean
/// something else in other letters.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Program {
    pub file: String,
    pub arguments: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    /// The id the dock uses for this app.
    pub id: String,
    pub name: String,
    /// What to open to start it; honours the shortcut's own arguments and folder.
    pub launch: String,
    /// The program a shortcut-based entry points at, lower-cased.
    pub target: Option<String>,
    /// The same program and its arguments, for giving it files to open (see [`crate::open_with`]).
    pub program: Option<Program>,
    /// An administrative tool of Windows itself, such as Event Viewer. Worth finding by name,
    /// not worth a place among the apps.
    pub tool: bool,
}

/// Programs that only open or run what they are given. A shortcut that gives one of them something is about that thing.
const OPENERS: [&str; 12] = [
    "cmd.exe",
    "powershell.exe",
    "pwsh.exe",
    "mmc.exe",
    "rundll32.exe",
    "mshta.exe",
    "wscript.exe",
    "cscript.exe",
    "control.exe",
    "msiexec.exe",
    "python.exe",
    "pythonw.exe",
];

/// The file name of a program, in small letters.
fn file_of(program: &str) -> String {
    program.rsplit(['\\', '/']).next().unwrap_or(program).to_lowercase()
}

/// Whether the windows of the program an entry points at are windows of that entry. Not when Windows itself runs in that program: many
/// computers come with an advertisement that is a shortcut to File Explorer with a web address, and every folder window would go by its
/// name. And not when the program only opens what the shortcut gives it, as a command prompt that some tool has added does.
fn stands_for(entry: &Entry, target: &str) -> bool {
    let given = entry.program.as_ref().is_some_and(|program| !program.arguments.trim().is_empty());
    host_of(target) == Host::No && !(given && OPENERS.contains(&file_of(target).as_str()))
}

/// Program paths that stand for a registered identifier: for [`crate::apps::set_known`].
/// A program that several differently identified entries point at is left out, since its path
/// alone does not say which of them a window belongs to, and so is one that does not stand for its
/// entry (`stands_for`).
pub fn aliases(entries: &[Entry]) -> HashMap<String, String> {
    let mut found: HashMap<String, Option<String>> = HashMap::new();
    for entry in entries {
        let Some(target) = &entry.target else { continue };
        if &entry.id == target || !stands_for(entry, target) {
            continue;
        }
        found
            .entry(target.clone())
            .and_modify(|id| {
                if id.as_deref() != Some(entry.id.as_str()) {
                    *id = None;
                }
            })
            .or_insert_with(|| Some(entry.id.clone()));
    }
    found.into_iter().filter_map(|(target, id)| Some((target, id?))).collect()
}

/// Entries in the list that are not apps: uninstallers, manuals, web links.
pub(crate) fn is_clutter(name: &str, target: Option<&str>) -> bool {
    let lower = name.to_lowercase();
    if lower.starts_with("uninstall") || lower.ends_with(" uninstaller") {
        return true;
    }
    let Some(target) = target else {
        return false;
    };
    let target = target.to_lowercase();
    let extension = target.rsplit_once('.').map_or("", |(_, e)| e);
    matches!(extension, "url" | "chm" | "txt" | "htm" | "html" | "pdf" | "rtf" | "md" | "hlp")
        || target.starts_with("http://")
        || target.starts_with("https://")
        || target.contains("unins0")
        || target.ends_with("uninstall.exe")
}

/// Whether a shortcut is a web link that is written as File Explorer with an address to open.
pub(crate) fn is_web_link(program: &Program) -> bool {
    let given = program.arguments.trim().trim_start_matches('"').to_lowercase();
    file_of(&program.file) == "explorer.exe" && (given.starts_with("http://") || given.starts_with("https://"))
}

/// Programs Windows files under "Windows Tools" that are for looking after the computer rather
/// than for everyday use. Management consoles (`.msc`) count without being listed.
const TOOLS: [&str; 12] = [
    "perfmon.exe",
    "resmon.exe",
    "msconfig.exe",
    "msinfo32.exe",
    "iscsicpl.exe",
    "odbcad32.exe",
    "mdsched.exe",
    "recoverydrive.exe",
    "dfrgui.exe",
    "cleanmgr.exe",
    "charmap.exe",
    "psr.exe",
];

/// Whether an entry is one of Windows' own administrative tools. `listed` is the name Windows
/// lists it under and `target` is where its shortcut points; either can give it away.
pub(crate) fn is_tool(listed: &str, target: Option<&str>) -> bool {
    [Some(listed), target].into_iter().flatten().any(|path| {
        let path = path.to_lowercase();
        let file = path.rsplit(['\\', '/']).next().unwrap_or(&path);
        // Only what ships inside Windows: a program of the same name elsewhere is someone's app.
        let system = path.contains(r"\system32\") || path.contains(r"\syswow64\") || path.starts_with('{');
        file.ends_with(".msc") || (system && TOOLS.contains(&file))
    })
}

/// The dock id for a list entry. An app that registered its own identifier keeps it. One that
/// did not is known to Windows only by its program file, and so is known to us the same way.
pub(crate) fn dock_id(listed: &str, target: Option<&str>) -> String {
    let generated = listed.contains('\\') || listed.contains('/');
    match target {
        Some(target) if generated && target.to_lowercase().ends_with(".exe") => target.to_lowercase(),
        _ => listed.to_owned(),
    }
}

/// Whether an app id is File Explorer, under either of the names it goes by.
pub fn is_file_manager(id: &str) -> bool {
    id == "Microsoft.Windows.Explorer" || id.to_lowercase().ends_with(r"\explorer.exe")
}

fn text(item: &IShellItem, form: SIGDN) -> Option<String> {
    // SAFETY: the returned string is ours to free, which `take_pwstr` does.
    unsafe { item.GetDisplayName(form).ok().map(|p| take_pwstr(p)) }.filter(|s| !s.is_empty())
}

fn property(item: &IShellItem, key: &PROPERTYKEY) -> Option<String> {
    // SAFETY: as above.
    unsafe { item.cast::<IShellItem2>().ok()?.GetString(key).ok().map(|p| take_pwstr(p)) }.filter(|s| !s.is_empty())
}

/// Where the shortcut in this file points, when that is a file or a folder with a path. Reads the file; needs COM on the
/// calling thread.
pub(crate) fn shortcut_target(path: &str) -> Option<String> {
    // SAFETY: COM call with a valid path string.
    let item: IShellItem = unsafe { SHCreateItemFromParsingName(&HSTRING::from(path), None::<&IBindCtx>) }.ok()?;
    property(&item, &PKEY_LINK_TARGET)
}

/// Every installed app, sorted by name. Needs COM on the calling thread; takes a moment.
pub fn installed() -> Vec<Entry> {
    let mut entries = Vec::with_capacity(256);
    // SAFETY: COM calls with valid arguments; every interface is released when dropped.
    unsafe {
        let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_AppsFolder, KF_FLAG_DEFAULT, None) else {
            return entries;
        };
        let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None::<&IBindCtx>, &BHID_EnumItems) else {
            return entries;
        };
        loop {
            let mut one: [Option<IShellItem>; 1] = [None];
            let mut fetched = 0u32;
            if items.Next(&mut one, Some(&mut fetched)).is_err() || fetched == 0 {
                break;
            }
            let Some(item) = one[0].take() else { break };
            let (Some(name), Some(listed)) = (text(&item, SIGDN_NORMALDISPLAY), text(&item, SIGDN_PARENTRELATIVEPARSING)) else {
                continue;
            };
            let target = property(&item, &PKEY_LINK_TARGET);
            if is_clutter(&name, target.as_deref()) {
                continue;
            }
            let (id, tool) = (dock_id(&listed, target.as_deref()), is_tool(&listed, target.as_deref()));
            let program = target
                .filter(|file| file.to_lowercase().ends_with(".exe"))
                .map(|file| Program { file, arguments: property(&item, &PKEY_LINK_ARGUMENTS).unwrap_or_default() });
            if program.as_ref().is_some_and(is_web_link) {
                continue;
            }
            entries.push(Entry {
                id,
                tool,
                name,
                launch: apps_folder_path(&listed),
                target: program.as_ref().map(|p| p.file.to_lowercase()),
                program,
            });
        }
    }
    entries.sort_by_cached_key(|e| e.name.to_lowercase());
    // Two shortcuts to one program are one app.
    let mut seen = std::collections::HashSet::new();
    entries.retain(|e| seen.insert(e.id.clone()));
    entries
}

/// The ids of the apps pinned to the Windows taskbar, in name order of their shortcuts, so that
/// a first run can start with a familiar dock. Apps from the Store keep their pins elsewhere and
/// are not found. Needs COM on the calling thread.
pub fn taskbar_pins() -> Vec<String> {
    let Some(roaming) = std::env::var_os("APPDATA") else {
        return Vec::new();
    };
    let folder = std::path::Path::new(&roaming).join(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar");
    let Ok(files) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut shortcuts: Vec<_> = files
        .flatten()
        .map(|f| f.path())
        .filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("lnk")))
        .collect();
    shortcuts.sort();
    let mut pins = Vec::new();
    for shortcut in shortcuts {
        // SAFETY: COM call with a valid path string.
        let item: Option<IShellItem> =
            unsafe { SHCreateItemFromParsingName(&HSTRING::from(shortcut.as_os_str()), None::<&IBindCtx>).ok() };
        let Some(item) = item else { continue };
        let target = property(&item, &PKEY_LINK_TARGET);
        let id = match (property(&item, &PKEY_APP_ID), target) {
            (Some(app_id), target) => dock_id(&app_id, target.as_deref()),
            (None, Some(target)) if target.to_lowercase().ends_with(".exe") => target.to_lowercase(),
            _ => continue,
        };
        // The file manager has its own place in the dock.
        if !is_file_manager(&id) && !pins.contains(&id) {
            pins.push(id);
        }
    }
    pins
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, target: Option<&str>) -> Entry {
        Entry { id: id.into(), name: id.into(), launch: String::new(), target: target.map(str::to_owned), program: None, tool: false }
    }

    #[test]
    fn windows_own_administrative_tools_are_recognised() {
        // Listed by a system folder and a console file.
        assert!(is_tool(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\services.msc", None));
        // Listed under a generated name; the shortcut gives it away.
        assert!(is_tool("Microsoft.AutoGenerated.{BB044BFD}", Some(r"C:\Windows\System32\eventvwr.msc")));
        assert!(is_tool("Microsoft.AutoGenerated.{C804BBA7}", Some(r"C:\WINDOWS\system32\perfmon.exe")));
        // Everyday programs that ship with Windows stay apps.
        assert!(!is_tool("Microsoft.AutoGenerated.{923DD477}", Some(r"C:\Windows\System32\Taskmgr.exe")));
        assert!(!is_tool(r"{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\notepad.exe", None));
        assert!(!is_tool("Microsoft.Windows.ControlPanel", None));
        // A program that merely shares a tool's name is someone's app.
        assert!(!is_tool("Vendor.App", Some(r"C:\Program Files\Vendor\charmap.exe")));
    }

    #[test]
    fn a_program_path_stands_for_its_registered_id_when_unambiguous() {
        let entries = [
            entry("Vendor.Editor", Some(r"c:\apps\editor.exe")),
            entry(r"c:\apps\plain.exe", Some(r"c:\apps\plain.exe")),
            entry("Browser.SiteOne", Some(r"c:\apps\browser_proxy.exe")),
            entry("Browser.SiteTwo", Some(r"c:\apps\browser_proxy.exe")),
            entry("Store.App_x!App", None),
        ];
        let found = aliases(&entries);
        assert_eq!(found.len(), 1);
        assert_eq!(found[r"c:\apps\editor.exe"], "Vendor.Editor");
    }

    /// An entry whose shortcut gives its program `arguments`.
    fn given(id: &str, file: &str, arguments: &str) -> Entry {
        let program = Some(Program { file: file.into(), arguments: arguments.into() });
        Entry { program, ..entry(id, Some(&file.to_lowercase())) }
    }

    #[test]
    fn a_shortcut_that_has_explorer_open_something_is_not_the_name_of_every_folder_window() {
        let advertisement = given("Microsoft.AutoGenerated.{5BF4E530}", r"C:\Windows\explorer.exe", "\"https://example.com/offer\"");
        assert!(aliases(&[advertisement.clone(), entry("Microsoft.Windows.Explorer", None)]).is_empty());
        assert!(is_web_link(advertisement.program.as_ref().unwrap()), "and it is a web link, which is no app");
        // Whatever it opens, and however it is registered.
        assert!(aliases(&[given("Vendor.Folder", r"C:\Windows\explorer.exe", r"C:\Things")]).is_empty());
        assert!(aliases(&[given("Vendor.Folder", r"C:\Windows\explorer.exe", "")]).is_empty());
    }

    #[test]
    fn a_program_that_runs_what_it_is_given_stands_for_none_of_it() {
        let (cmd, python) = (r"C:\Windows\System32\cmd.exe", r"C:\Python\pythonw.exe");
        assert!(aliases(&[given("Microsoft.AutoGenerated.{1}", cmd, "/k vars.bat"), given("Microsoft.AutoGenerated.{2}", python, "idle.pyw")]).is_empty());
        // An app that is started with a word of its own is still that app, and so is a runner that is given nothing.
        let found = aliases(&[
            given("Microsoft.AutoGenerated.{3}", r"C:\Windows\System32\Taskmgr.exe", "/7"),
            given("Vendor.App", r"C:\Vendor\app.exe", "--first"),
            given("Vendor.Prompt", cmd, " "),
        ]);
        assert_eq!(found[r"c:\windows\system32\taskmgr.exe"], "Microsoft.AutoGenerated.{3}");
        assert_eq!(found[r"c:\vendor\app.exe"], "Vendor.App");
        assert_eq!(found[r"c:\windows\system32\cmd.exe"], "Vendor.Prompt");
    }

    #[test]
    fn only_explorer_with_a_web_address_is_a_web_link() {
        let link = |file: &str, arguments: &str| is_web_link(&Program { file: file.into(), arguments: arguments.into() });
        assert!(link(r"C:\WINDOWS\Explorer.EXE", "HTTPS://example.com") && link("explorer.exe", " \"http://example.com\""));
        assert!(!link(r"C:\Windows\explorer.exe", "") && !link(r"C:\Windows\explorer.exe", r"shell:Downloads"));
        assert!(!link(r"C:\Vendor\browser.exe", "https://example.com"), "a site that someone keeps as an app of their browser");
    }

    #[test]
    fn the_file_manager_is_recognised_under_both_names() {
        assert!(is_file_manager("Microsoft.Windows.Explorer"));
        assert!(is_file_manager(r"C:\Windows\explorer.exe"));
        assert!(!is_file_manager(r"c:\tools\fileexplorer.exe"));
    }

    #[test]
    fn uninstallers_and_documents_are_left_out() {
        assert!(is_clutter("Uninstall Thing", None));
        assert!(is_clutter("Thing Help", Some(r"C:\Program Files\Thing\help.chm")));
        assert!(is_clutter("Thing on the Web", Some("https://example.com/")));
        assert!(is_clutter("Remove Thing", Some(r"C:\Program Files\Thing\unins000.exe")));
        assert!(!is_clutter("Thing", Some(r"C:\Program Files\Thing\thing.exe")));
        assert!(!is_clutter("Calculator", None));
    }

    #[test]
    fn ids_match_what_the_window_tracker_would_say() {
        // Registered identifiers are kept as they are.
        assert_eq!(dock_id("Microsoft.WindowsCalculator_8wekyb3d8bbwe!App", None), "Microsoft.WindowsCalculator_8wekyb3d8bbwe!App");
        assert_eq!(dock_id("Chrome", Some(r"C:\Program Files\Google\Chrome\Application\chrome.exe")), "Chrome");
        // Generated ones give way to the program's path, lower-cased.
        assert_eq!(
            dock_id(r"{6D809377-6AF0-444B-8957-A3773F02200E}\Git\git-bash.exe", Some(r"C:\Program Files\Git\git-bash.exe")),
            r"c:\program files\git\git-bash.exe"
        );
        // A shortcut to something that is not a program keeps its listed id.
        assert_eq!(dock_id(r"{GUID}\Thing\run.bat", Some(r"C:\Thing\run.bat")), r"{GUID}\Thing\run.bat");
    }
}
