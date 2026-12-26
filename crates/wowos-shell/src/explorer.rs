//! What is selected in a window of File Explorer, or on the desktop, and whether its list of files has the keyboard.
//!
//! Explorer keeps a list of its windows for other programs, and each can be asked for its view. The answers of [`selected`] come from
//! Explorer itself, so whoever asks waits for as long as it takes to answer. It is for a thread that nobody waits for without a limit,
//! and never for the one that holds a key (`space.rs`). [`list_in_front`] asks Windows only and does not wait.

use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, CoTaskMemFree, IDispatch, IServiceProvider};
use windows::Win32::System::SystemServices::{SFGAO_FLAGS, SFGAO_FOLDER, SFGAO_STREAM};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::{
    IFolderView2, IShellBrowser, IShellItem, IShellWindows, IWebBrowserApp, SID_STopLevelBrowser, SIGDN, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY, SVGIO_SELECTION,
    SVSI_SELECT, SWC_DESKTOP, SWFO_NEEDDISPATCH, ShellWindows,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GA_PARENT, GUI_INMENUMODE, GUI_INMOVESIZE, GUI_POPUPMENUMODE, GUI_SYSTEMMENUMODE, GUITHREADINFO, GetAncestor, GetClassNameW, GetForegroundWindow,
    GetGUIThreadInfo, GetWindowThreadProcessId,
};
use windows::core::{Interface, Result, w};

/// A file or a folder that is selected.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Selected {
    /// As Explorer shows it, which may be without its extension.
    pub name: String,
    pub path: String,
    pub folder: bool,
    /// How many are selected, with this one.
    pub count: u32,
}

/// A window with folders in it.
const FOLDER_WINDOW: &str = "CabinetWClass";
/// The desktop, whose icons are in one of these.
const DESKTOP: [&str; 2] = ["Progman", "WorkerW"];
/// The lists of files, in a folder's window and on the desktop, and what each is in.
const LISTS: [&str; 2] = ["DirectUIHWND", "SysListView32"];
const VIEW: &str = "SHELLDLL_DefView";

fn class_of(window: HWND) -> String {
    let mut name = [0u16; 64];
    // SAFETY: the buffer is as long as the slice says.
    let length = unsafe { GetClassNameW(window, &mut name) };
    String::from_utf16_lossy(&name[..usize::try_from(length).unwrap_or(0)])
}

/// Whether this is a window of Explorer that has files in it.
pub fn is_explorer(window: HWND) -> bool {
    let class = class_of(window);
    class == FOLDER_WINDOW || DESKTOP.contains(&class.as_str())
}

/// Whether the keyboard is in a list of files, by the window that has it and the one that is in. A name that is being changed is in a
/// box of its own inside the list, and the address and the search box are no part of the view at all.
fn is_list(focus: &str, parent: &str) -> bool {
    LISTS.contains(&focus) && parent == VIEW
}

/// The window of Explorer that is in front, if its list of files has the keyboard and no menu is open.
pub fn list_in_front() -> Option<HWND> {
    // SAFETY: plain queries; the structure has its size set.
    unsafe {
        let window = GetForegroundWindow();
        if window.is_invalid() || !is_explorer(window) {
            return None;
        }
        let thread = GetWindowThreadProcessId(window, None);
        let mut info = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
        GetGUIThreadInfo(thread, &mut info).ok()?;
        let busy = GUI_INMENUMODE | GUI_POPUPMENUMODE | GUI_SYSTEMMENUMODE | GUI_INMOVESIZE;
        if info.flags.0 & busy.0 != 0 || info.hwndFocus.is_invalid() {
            return None;
        }
        is_list(&class_of(info.hwndFocus), &class_of(GetAncestor(info.hwndFocus, GA_PARENT))).then_some(window)
    }
}

/// What is selected in this window: the one item, or among several the one that the keys move from. None when nothing is selected, or
/// something that is no file or folder, such as a part of the Control Panel.
///
/// Needs COM on this thread, with an apartment of its own (`ComGuard::apartment`): Windows refuses one of the questions, which window a
/// tab has, to a thread without one.
pub fn selected(window: HWND) -> Result<Option<Selected>> {
    match view_of(window)? {
        Some(view) => chosen(&view),
        None => Ok(None),
    }
}

/// The view that is on top in this window. None when Explorer does not have the window on its list, as one that is just closing.
fn view_of(window: HWND) -> Result<Option<IFolderView2>> {
    // SAFETY: COM calls with valid arguments. What they give is released when it is dropped.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        if DESKTOP.contains(&class_of(window).as_str()) {
            let (place, nothing, mut handle) = (VARIANT::from(0i32), VARIANT::default(), 0);
            let desktop = windows.FindWindowSW(&place, &nothing, SWC_DESKTOP, &mut handle, SWFO_NEEDDISPATCH)?;
            return browser_of(&desktop)?.QueryActiveShellView()?.cast().map(Some);
        }
        // A window with several tabs is on the list once for each. The tab that is seen is the first of these windows in it.
        let tab = FindWindowExW(Some(window), None, w!("ShellTabWindowClass"), None).ok();
        for index in 0..windows.Count()? {
            // One that has gone since they were counted has no item.
            let Ok(entry) = windows.Item(&VARIANT::from(index)) else { continue };
            let of_window = entry.cast::<IWebBrowserApp>().and_then(|app| app.HWND()).is_ok_and(|handle| handle.0 == window.0 as isize);
            if !of_window {
                continue;
            }
            let browser = browser_of(&entry)?;
            if tab.is_none() || browser.GetWindow().ok() == tab {
                return browser.QueryActiveShellView()?.cast().map(Some);
            }
        }
    }
    Ok(None)
}

fn browser_of(entry: &IDispatch) -> Result<IShellBrowser> {
    let provider: IServiceProvider = entry.cast()?;
    // SAFETY: a COM call with valid arguments.
    unsafe { provider.QueryService(&SID_STopLevelBrowser) }
}

fn chosen(view: &IFolderView2) -> Result<Option<Selected>> {
    // SAFETY: COM calls with valid arguments. The item's id is ours to free, once.
    unsafe {
        // Counted and not listed: everything in a folder with thousands of files may be selected.
        let count = view.ItemCount(SVGIO_SELECTION)?;
        if count <= 0 {
            return Ok(None);
        }
        let mut index = None;
        if count > 1
            && let Ok(focused) = view.GetFocusedItem()
            && let Ok(id) = view.Item(focused)
        {
            let state = view.GetSelectionState(id).unwrap_or(0);
            CoTaskMemFree(Some(id.cast_const().cast()));
            index = (state & SVSI_SELECT.0 as u32 != 0).then_some(focused);
        }
        let index = match index {
            Some(index) => index,
            None => view.GetSelectedItem(0)?,
        };
        if index < 0 {
            return Ok(None);
        }
        let item: IShellItem = view.GetItem(index)?;
        let Ok(path) = text(&item, SIGDN_FILESYSPATH) else { return Ok(None) };
        let name = text(&item, SIGDN_NORMALDISPLAY).unwrap_or_else(|_| path.clone());
        // An archive is a folder to Explorer, and a file as well.
        let kind = item.GetAttributes(SFGAO_FLAGS(SFGAO_FOLDER.0 | SFGAO_STREAM.0)).unwrap_or_default();
        let folder = kind.0 & (SFGAO_FOLDER.0 | SFGAO_STREAM.0) == SFGAO_FOLDER.0;
        Ok(Some(Selected { name, path, folder, count: count.unsigned_abs() }))
    }
}

fn text(item: &IShellItem, which: SIGDN) -> Result<String> {
    // SAFETY: the text is ours to free, and is copied before that.
    unsafe {
        let name = item.GetDisplayName(which)?;
        let text = String::from_utf16_lossy(name.as_wide());
        CoTaskMemFree(Some(name.0.cast_const().cast()));
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::PathBuf;
    use std::process::Command;
    use std::sync::{Arc, mpsc};
    use std::thread;
    use std::time::{Duration, Instant};

    use windows::Win32::Foundation::{LPARAM, WPARAM};
    use windows::Win32::UI::Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY, VK_ESCAPE, VK_SPACE};
    use windows::Win32::UI::Shell::{SVGIO_ALLVIEW, SVSI_DESELECTOTHERS, SVSI_EDIT, SVSI_FOCUSED};
    use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};

    use super::*;
    use crate::com::ComGuard;
    use crate::space::{self, Heard, Keys};
    use crate::util::hwnd_id;

    #[test]
    fn only_the_list_itself_counts() {
        assert!(is_list("DirectUIHWND", VIEW), "a folder's window");
        assert!(is_list("SysListView32", VIEW), "the desktop");
        // A name that is being changed, on the desktop and in a folder.
        assert!(!is_list("Edit", "SysListView32") && !is_list("Edit", "DirectUIHWND"));
        // The rest of the window is made of the same parts, or of others.
        assert!(!is_list("DirectUIHWND", "DUIViewWndClassName"));
        assert!(!is_list("SysTreeView32", "NamespaceTreeControl"));
        assert!(!is_list("InputSiteWindowClass", "Microsoft.UI.Content.DesktopChildSiteBridge"));
        assert!(!is_list("", "") && !is_list("", VIEW));
    }

    /// A folder of the test's own that is open in Explorer. Both are gone when the test is over.
    struct Shown {
        folder: PathBuf,
        view: IFolderView2,
        window: HWND,
    }

    impl Shown {
        fn new(files: &[&str]) -> Shown {
            let folder = std::env::temp_dir().join(format!("wowos-explorer-{}", std::process::id()));
            fs::create_dir_all(folder.join("a folder")).expect("the folder is made");
            for name in files {
                fs::write(folder.join(name), name).expect("the file is written");
            }
            Command::new("explorer.exe").arg(&folder).spawn().expect("Explorer is there");
            let until = Instant::now() + Duration::from_secs(15);
            loop {
                // The window is there before the files are in it.
                // SAFETY: a COM call with valid arguments.
                if let Some((window, view)) = Shown::find(&folder)
                    && unsafe { view.ItemCount(SVGIO_ALLVIEW) } == Ok(files.len() as i32 + 1)
                {
                    return Shown { folder, view, window };
                }
                assert!(Instant::now() < until, "Explorer has not shown the folder");
                std::thread::sleep(Duration::from_millis(100));
            }
        }

        /// The window with this folder. Of the others nothing is asked but which folder they show.
        fn find(folder: &std::path::Path) -> Option<(HWND, IFolderView2)> {
            // SAFETY: COM calls with valid arguments; the id is freed once.
            unsafe {
                let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER).ok()?;
                (0..windows.Count().ok()?).find_map(|index| {
                    let entry = windows.Item(&VARIANT::from(index)).ok()?;
                    let view: IFolderView2 = browser_of(&entry).ok()?.QueryActiveShellView().ok()?.cast().ok()?;
                    let place: windows::Win32::UI::Shell::IPersistFolder2 = view.GetFolder().ok()?;
                    let id = place.GetCurFolder().ok()?;
                    let item: Result<IShellItem> = windows::Win32::UI::Shell::SHCreateItemFromIDList(id);
                    CoTaskMemFree(Some(id.cast_const().cast()));
                    let path = text(&item.ok()?, SIGDN_FILESYSPATH).ok()?;
                    let handle = entry.cast::<IWebBrowserApp>().and_then(|app| app.HWND()).ok()?;
                    path.eq_ignore_ascii_case(&folder.to_string_lossy()).then_some((HWND(handle.0 as *mut _), view))
                })
            }
        }

        /// Selects the items at these places. The keys then move from the last.
        fn select(&self, places: &[i32]) {
            // SAFETY: COM calls with valid arguments.
            unsafe {
                self.view.SelectItem(-1, SVSI_DESELECTOTHERS.0 as u32).expect("nothing is selected");
                for place in places {
                    self.view.SelectItem(*place, (SVSI_SELECT.0 | SVSI_FOCUSED.0) as u32).expect("the item is selected");
                }
            }
        }
    }

    impl Drop for Shown {
        fn drop(&mut self) {
            // SAFETY: a plain call; the window is one that this test had opened.
            let _ = unsafe { PostMessageW(Some(self.window), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            std::thread::sleep(Duration::from_millis(500));
            let _ = fs::remove_dir_all(&self.folder);
        }
    }

    #[test]
    #[ignore = "opens a window of File Explorer for a moment"]
    fn live_what_is_selected_is_what_explorer_has() {
        // As on the thread that asks.
        let _com = ComGuard::apartment();
        let shown = Shown::new(&["b.txt", "c.png", "d.zip"]);
        assert!(is_explorer(shown.window));
        let ask = || selected(shown.window).expect("Explorer answers");
        shown.select(&[]);
        assert_eq!(ask(), None);
        // The order is that of the names, folders first.
        shown.select(&[0]);
        let folder = ask().expect("the folder");
        assert_eq!((folder.name.as_str(), folder.folder, folder.count), ("a folder", true, 1));
        assert_eq!(folder.path, shown.folder.join("a folder").to_string_lossy());
        shown.select(&[1]);
        let file = ask().expect("the file");
        assert_eq!((file.path, file.folder, file.count), (shown.folder.join("b.txt").to_string_lossy().into_owned(), false, 1));
        shown.select(&[3]);
        assert!(!ask().expect("the archive").folder, "an archive is a file");
        // Among several, the one the keys move from.
        shown.select(&[3, 1, 2]);
        let several = ask().expect("three of them");
        assert_eq!((several.path, several.count), (shown.folder.join("c.png").to_string_lossy().into_owned(), 3));
        let took: Vec<_> = (0..20)
            .map(|_| {
                let start = Instant::now();
                ask();
                start.elapsed()
            })
            .collect();
        println!("asked 20 times: {:?} to {:?}", took.iter().min().unwrap_or(&Duration::ZERO), took.iter().max().unwrap_or(&Duration::ZERO));
    }

    /// Nothing is typed: `Keys::pretend` says to the thread what Windows says to it when a key is pressed.
    #[test]
    #[ignore = "opens a window of File Explorer in front of everything, so nobody may be at the computer"]
    fn live_space_is_held_in_a_list_of_files_and_nowhere_else() {
        let _com = ComGuard::apartment();
        let is_free = |key: VIRTUAL_KEY| {
            // SAFETY: plain calls; what was taken is given back at once.
            unsafe {
                let taken = RegisterHotKey(None, 77, MOD_NOREPEAT, u32::from(key.0)).is_ok();
                taken && UnregisterHotKey(None, 77).is_ok()
            }
        };
        let until = |what: &str, is: &dyn Fn() -> bool| {
            let start = Instant::now();
            while !is() {
                assert!(start.elapsed() < Duration::from_secs(5), "{what}");
                thread::sleep(Duration::from_millis(5));
            }
            println!("{what}: after {:?}", start.elapsed());
        };
        assert!(is_free(VK_SPACE) && is_free(VK_ESCAPE), "nobody else holds them");
        let keys = Arc::new(Keys::default());
        let (tell, hear) = mpsc::channel();
        let holding = keys.clone();
        let holder = thread::spawn(move || {
            space::run(&holding, |heard| {
                let _ = tell.send(heard);
            })
        });
        let heard = || hear.recv_timeout(Duration::from_secs(2)).ok();
        {
            let shown = Shown::new(&["b.txt", "c.png"]);
            let window = hwnd_id(shown.window);
            until("the list has the keyboard", &|| list_in_front().map(hwnd_id) == Some(window));
            until("Space is held", &|| !is_free(VK_SPACE));
            assert!(is_free(VK_ESCAPE), "Escape is not, while nothing is shown");
            shown.select(&[1]);
            // Nobody's hand was on the mouse or an arrow key, so it is taken for a letter. By then the name is finished.
            thread::sleep(Duration::from_millis(1200));
            keys.pretend(false);
            assert_eq!(heard(), Some(Heard::Space(window)));
            keys.set_open(true);
            until("Escape is held too", &|| !is_free(VK_ESCAPE));
            shown.select(&[2]);
            assert_eq!(heard(), Some(Heard::Moved(window)));
            thread::sleep(Duration::from_millis(200));
            while hear.try_recv().is_ok() {}
            keys.pretend(true);
            assert_eq!(heard(), Some(Heard::Escape));
            keys.set_open(false);
            until("Escape is given back", &|| is_free(VK_ESCAPE));
            // SAFETY: a COM call with valid arguments.
            unsafe { shown.view.SelectItem(1, (SVSI_SELECT.0 | SVSI_FOCUSED.0 | SVSI_EDIT.0) as u32) }.expect("its name can be changed");
            until("Space is free while a name is changed", &|| is_free(VK_SPACE));
            shown.select(&[2]);
            until("and held again after that", &|| !is_free(VK_SPACE));
        }
        until("Space is given back when the window has gone", &|| is_free(VK_SPACE));
        keys.stop();
        holder.join().expect("it ends");
        assert_eq!(hear.try_iter().count(), 0);
    }

    #[test]
    #[ignore = "asks Explorer about the desktop"]
    fn live_the_desktop_can_be_asked_too() {
        let _com = ComGuard::apartment();
        // SAFETY: a plain query.
        let desktop = unsafe { windows::Win32::UI::WindowsAndMessaging::FindWindowW(w!("Progman"), None) }.expect("there is a desktop");
        // What is selected there is the person's own affair.
        assert!(is_explorer(desktop) && selected(desktop).is_ok());
    }
}
