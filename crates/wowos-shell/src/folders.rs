//! Folders that the person keeps in the dock, next to Downloads, and the window in which the person chooses one.
//!
//! One is kept by its path and by the name that Windows shows for it, which for some folders is not the last part of the path. The
//! pages are told the name only, and an id that is made from the path. The same window, in Windows' own words and with its own look, is
//! how the person chooses a settings file to load or the place of one to save: [`choose`] is the one function for all three asks.

use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IBindCtx};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::{
    FOS_FILEMUSTEXIST, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FOS_PATHMUSTEXIST, FOS_PICKFOLDERS, FileOpenDialog, FileSaveDialog,
    IFileDialog, IFileOpenDialog, IFileSaveDialog, IShellItem, SHCreateItemFromParsingName, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
};
use windows::Win32::UI::WindowsAndMessaging::{EnumThreadWindows, IsWindowVisible};
use windows::core::{BOOL, HSTRING, Interface, Result, w};

use crate::control;
use crate::model::KeptFolder;
use crate::util::take_pwstr;

/// The most folders that the dock keeps.
pub const MOST: usize = 20;

/// The longest that the path of one may be, in bytes, and its name, in letters.
const LONGEST_PATH: usize = 1024;
const LONGEST_NAME: usize = 100;

/// What the id of a kept folder begins with.
const PREFIX: &str = "folder:";

/// Whether this is the id of a kept folder.
pub fn is_id(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// The id of the folder at `path`: the same in every run, and however the letters of the path are written. The path cannot be read from it.
pub fn id_of(path: &str) -> String {
    // FNV-1a. What Rust hashes with may change from one version to the next.
    let hash = path.to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3));
    format!("{PREFIX}{hash:016x}")
}

fn may_be_kept(path: &str) -> bool {
    path.len() <= LONGEST_PATH && !path.chars().any(char::is_control) && Path::new(path).is_absolute()
}

/// The last part of a path. The root of a drive has only its letter.
fn last_part(path: &str) -> &str {
    let path = path.trim_end_matches('\\');
    path.rsplit('\\').next().unwrap_or(path)
}

fn kept(path: &str, name: &str) -> KeptFolder {
    let clean: String = name.chars().filter(|c| !c.is_control()).take(LONGEST_NAME).collect();
    let name = match clean.trim() {
        "" => last_part(path),
        name => name,
    };
    KeptFolder { path: path.to_owned(), name: name.to_owned() }
}

/// The folders as they may be kept: each once, in the person's order, none without a full path, and no more than `MOST`.
pub fn tidy(folders: &[KeptFolder]) -> Vec<KeptFolder> {
    let mut seen = HashSet::new();
    let usable = folders.iter().filter(|folder| may_be_kept(&folder.path) && seen.insert(id_of(&folder.path)));
    usable.take(MOST).map(|folder| kept(&folder.path, &folder.name)).collect()
}

/// The folders with `new` in front of the folder `before`, or behind them all when that is not one of them. A folder that was there
/// already goes to its new place. None when that would be too many.
pub fn with(folders: &[KeptFolder], new: &[KeptFolder], before: Option<&str>) -> Option<Vec<KeptFolder>> {
    let coming: HashSet<String> = new.iter().map(|folder| id_of(&folder.path)).collect();
    let at = folders.iter().position(|folder| Some(id_of(&folder.path).as_str()) == before).unwrap_or(folders.len());
    let (front, back) = folders.split_at(at);
    let stay = |part: &[KeptFolder]| part.iter().filter(|folder| !coming.contains(&id_of(&folder.path))).cloned().collect::<Vec<_>>();
    let all = [stay(front), new.to_vec(), stay(back)].concat();
    (all.len() <= MOST.max(folders.len())).then_some(all)
}

/// The folders with the one of this id in front of `before`, or last. As they are when there is none, or when it is to go in front of itself.
pub fn moved(folders: &[KeptFolder], id: &str, before: Option<&str>) -> Vec<KeptFolder> {
    match folders.iter().find(|folder| id_of(&folder.path) == id) {
        Some(folder) if before != Some(id) => with(folders, std::slice::from_ref(folder), before).unwrap_or_else(|| folders.to_vec()),
        _ => folders.to_vec(),
    }
}

/// The folder at `path`, if there is one that can be kept. Waits for as long as the place of the path takes to answer. Call with COM initialised.
pub fn look(path: &str) -> Option<KeptFolder> {
    if !may_be_kept(path) || !fs::metadata(path).is_ok_and(|about| about.is_dir()) {
        return None;
    }
    // SAFETY: a COM call with valid arguments.
    let item = unsafe { SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(path), None::<&IBindCtx>) };
    Some(kept(path, &item.and_then(|item| shown_name(&item)).unwrap_or_default()))
}

fn shown_name(item: &IShellItem) -> Result<String> {
    // SAFETY: a COM call; the text it gives us is ours to free, which `take_pwstr` does.
    unsafe { item.GetDisplayName(SIGDN_NORMALDISPLAY).map(|text| take_pwstr(text)) }
}

/// What the person is asked to choose, in Windows' own window for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ask {
    /// A folder.
    Folder,
    /// A settings file to read.
    OpenSettings,
    /// Where to write a settings file.
    SaveSettings,
}

/// What came of an ask.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    /// The person chose this: its path, and the name Windows shows for it.
    Path { path: String, name: String },
    /// The person closed the window without choosing, or chose what has no path.
    Cancelled,
    /// Another window of the kind is open already, and has been brought to the front.
    Busy,
}

impl Answer {
    /// The folder that was chosen, for an ask of a folder.
    pub fn folder(self) -> Option<KeptFolder> {
        match self {
            Answer::Path { path, name } => Some(kept(&path, &name)),
            Answer::Cancelled | Answer::Busy => None,
        }
    }
}

/// The path that `WOWOS_CHOOSE` names, if it names one: an empty value counts as none.
fn answer_in(value: Option<&OsStr>) -> Option<Answer> {
    let path = value?.to_str().filter(|path| !path.is_empty())?;
    Some(if may_be_kept(path) { Answer::Path { path: path.to_owned(), name: last_part(path).to_owned() } } else { Answer::Cancelled })
}

/// What the environment answers in place of the person, in a development build: `WOWOS_CHOOSE=<path>` is the answer to every ask, with no
/// window shown, so that a test can drive the commands that choose. A release build never reads it. None when it is not set.
pub fn answered_by_environment() -> Option<Answer> {
    if cfg!(debug_assertions) { answer_in(std::env::var_os("WOWOS_CHOOSE").as_deref()) } else { None }
}

/// The thread on which the person is choosing now, or 0.
static CHOOSING: AtomicU32 = AtomicU32::new(0);

struct Choosing;

impl Choosing {
    /// Takes the one place there is for a choice, for the thread `here`. The thread that has it already when it is taken.
    fn begin(here: u32) -> std::result::Result<Choosing, u32> {
        CHOOSING.compare_exchange(0, here, Ordering::SeqCst, Ordering::SeqCst).map(|_| Choosing)
    }
}

impl Drop for Choosing {
    fn drop(&mut self) {
        CHOOSING.store(0, Ordering::SeqCst);
    }
}

/// Has the person choose what `ask` says, in Windows' own window for that and in the language of Windows. `Cancelled` when they chose
/// nothing, or something that has no path. While that window is open another call only brings it to the front and answers `Busy`. Waits for
/// the person: only on a thread of its own, with COM for an apartment. In a development build `WOWOS_CHOOSE` can answer in the person's place
/// ([`answered_by_environment`]), which a caller asks first.
pub fn choose(ask: Ask) -> Answer {
    // SAFETY: only asks for a number.
    let here = unsafe { GetCurrentThreadId() };
    let _choosing = match Choosing::begin(here) {
        Ok(choosing) => choosing,
        Err(other) => {
            bring_forward(other);
            return Answer::Busy;
        }
    };
    // From here on this thread is busy with the window. If there is no other for it, the window may open behind the one in front, and the
    // next call brings it.
    let _ = thread::Builder::new().name("wowos-raise-chooser".into()).spawn(move || bring_forward(here));
    match show(ask) {
        Ok((path, name)) if may_be_kept(&path) => Answer::Path { path, name },
        _ => Answer::Cancelled,
    }
}

/// The window for `ask`: the path of what was chosen, and its name.
fn show(ask: Ask) -> Result<(String, String)> {
    // SAFETY: COM calls with valid arguments; the text is ours to free, which `take_pwstr` does.
    unsafe {
        let window: IFileDialog = match ask {
            Ask::Folder | Ask::OpenSettings => CoCreateInstance::<_, IFileOpenDialog>(&FileOpenDialog, None, CLSCTX_INPROC_SERVER)?.cast()?,
            Ask::SaveSettings => CoCreateInstance::<_, IFileSaveDialog>(&FileSaveDialog, None, CLSCTX_INPROC_SERVER)?.cast()?,
        };
        let options = window.GetOptions()? | FOS_FORCEFILESYSTEM;
        let files = [COMDLG_FILTERSPEC { pszName: w!("JSON (*.json)"), pszSpec: w!("*.json") }];
        match ask {
            Ask::Folder => window.SetOptions(options | FOS_PICKFOLDERS)?,
            Ask::OpenSettings => {
                window.SetOptions(options | FOS_FILEMUSTEXIST | FOS_PATHMUSTEXIST)?;
                window.SetFileTypes(&files)?;
                window.SetDefaultExtension(w!("json"))?;
            }
            Ask::SaveSettings => {
                // Windows asks whether to replace a file that is there, in its own words.
                window.SetOptions(options | FOS_OVERWRITEPROMPT | FOS_PATHMUSTEXIST)?;
                window.SetFileTypes(&files)?;
                window.SetDefaultExtension(w!("json"))?;
                window.SetFileName(w!("wowos-settings.json"))?;
            }
        }
        window.Show(None)?;
        let item = window.GetResult()?;
        Ok((take_pwstr(item.GetDisplayName(SIGDN_FILESYSPATH)?), shown_name(&item).unwrap_or_default()))
    }
}

/// How long the window may take to open, for which much is read from the disk the first time, and how often it is looked for.
const OPENS_WITHIN: Duration = Duration::from_secs(10);
const LOOKED_FOR_EVERY: Duration = Duration::from_millis(15);

/// Brings the window in which the thread `chooser` lets the person choose to the front, with the keyboard, as soon as it is there. By itself
/// it may stay behind another program's: Windows lets a program put a window in front only while the program is the one in use, and the menu
/// in which the person asked for this has given the keyboard back by now.
fn bring_forward(chooser: u32) {
    let until = Instant::now() + OPENS_WITHIN;
    while CHOOSING.load(Ordering::SeqCst) == chooser && Instant::now() < until {
        if let Some(window) = window_of(chooser) {
            control::activate(window);
            return;
        }
        thread::sleep(LOOKED_FOR_EVERY);
    }
}

/// The window of a thread that is on the screen and can be used. One that has opened another in front of itself cannot.
fn window_of(thread: u32) -> Option<HWND> {
    unsafe extern "system" fn usable(window: HWND, found: LPARAM) -> BOOL {
        // SAFETY: `found` is the address of a local of the caller, which waits for this.
        unsafe {
            if IsWindowVisible(window).as_bool() && IsWindowEnabled(window).as_bool() {
                *(found.0 as *mut Option<HWND>) = Some(window);
                return false.into();
            }
        }
        true.into()
    }
    let mut found: Option<HWND> = None;
    // SAFETY: the callback gets the address of a local that outlives the call. The answer is only whether it went through all of them.
    let _ = unsafe { EnumThreadWindows(thread, Some(usable), LPARAM(&raw mut found as isize)) };
    found
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::com::ComGuard;

    fn folder(path: &str) -> KeptFolder {
        KeptFolder { path: path.into(), name: last_part(path).into() }
    }

    fn names(folders: &[KeptFolder]) -> Vec<&str> {
        folders.iter().map(|folder| folder.name.as_str()).collect()
    }

    fn three() -> Vec<KeptFolder> {
        [r"D:\a", r"D:\b", r"D:\c"].map(folder).to_vec()
    }

    #[test]
    fn an_id_is_the_same_for_the_same_folder_and_says_nothing_of_it() {
        let id = id_of(r"C:\Users\ann\Projects");
        assert_eq!(id, id_of(r"c:\users\ANN\projects"));
        assert_ne!(id, id_of(r"C:\Users\ann\Project"));
        assert!(is_id(&id) && !id.contains("ann") && id.len() == PREFIX.len() + 16, "{id}");
        // It is in nobody's settings file, but a page may have it in hand while the program is replaced by a newer one.
        assert_eq!(id_of(r"D:\a"), "folder:61c440683e7a23dc");
        assert!(!is_id("downloads") && !is_id("folder"));
    }

    #[test]
    fn what_is_kept_is_tidy() {
        let given = [
            folder(r"D:\Work"),
            KeptFolder { path: r"d:\WORK".into(), name: "the same one".into() },
            folder("Work"),
            folder(r"\Work"),
            folder(""),
            folder("D:\\a\nb"),
            folder(&format!(r"D:\{}", "x".repeat(LONGEST_PATH))),
            KeptFolder { path: r"\\srv\share\Plans".into(), name: "  Plans\r\n ".into() },
            KeptFolder { path: r"E:\".into(), name: String::new() },
        ];
        let kept = tidy(&given);
        assert_eq!(names(&kept), ["Work", "Plans", "E:"]);
        assert_eq!(kept[0].path, r"D:\Work");
        assert_eq!(tidy(&kept), kept, "as it is, it stays as it is");
        assert_eq!(tidy(&(0..50).map(|n| folder(&format!(r"D:\{n}"))).collect::<Vec<_>>()).len(), MOST);
        let long = KeptFolder { path: r"D:\x".into(), name: "é".repeat(LONGEST_NAME + 1) };
        assert_eq!(tidy(&[long])[0].name, "é".repeat(LONGEST_NAME));
    }

    #[test]
    fn a_new_one_goes_where_it_is_put() {
        let at = |before: Option<&str>| {
            let all = with(&three(), &[folder(r"D:\new")], before.map(|path| id_of(path)).as_deref()).expect("there is room");
            names(&all).join(" ")
        };
        assert_eq!(at(Some(r"D:\a")), "new a b c");
        assert_eq!(at(Some(r"D:\c")), "a b new c");
        assert_eq!(at(None), "a b c new");
        assert_eq!(at(Some(r"D:\gone")), "a b c new", "in front of one that is not there any more");
        // Several at once keep their order, and one that is there already goes with them.
        let all = with(&three(), &[folder(r"D:\x"), folder(r"D:\C"), folder(r"D:\y")], Some(&id_of(r"D:\b"))).expect("there is room");
        assert_eq!(names(&all), ["a", "x", "C", "y", "b"]);
    }

    #[test]
    fn there_are_no_more_than_the_dock_keeps() {
        let full: Vec<_> = (0..MOST).map(|n| folder(&format!(r"D:\{n}"))).collect();
        assert_eq!(with(&full, &[folder(r"D:\one more")], None), None);
        assert_eq!(with(&full, &[folder(r"D:\3")], None).map(|all| all.len()), Some(MOST), "one of them may still move");
    }

    #[test]
    fn one_moves_among_the_others() {
        let to = |id: &str, before: Option<&str>| names(&moved(&three(), &id_of(id), before.map(|path| id_of(path)).as_deref())).join(" ");
        assert_eq!(to(r"D:\c", Some(r"D:\a")), "c a b");
        assert_eq!(to(r"D:\a", Some(r"D:\c")), "b a c");
        assert_eq!(to(r"D:\a", None), "b c a");
        assert_eq!(to(r"D:\b", Some(r"D:\b")), "a b c", "in front of itself");
        assert_eq!(to(r"D:\b", Some(r"D:\c")), "a b c", "where it is");
        assert_eq!(to(r"D:\gone", None), "a b c");
    }

    #[test]
    fn the_window_to_bring_forward_is_one_that_can_be_used() {
        use windows::Win32::UI::WindowsAndMessaging::{
            CreateWindowExW, DestroyWindow, WINDOW_STYLE, WS_DISABLED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW, WS_POPUP, WS_VISIBLE,
        };
        use windows::core::w;

        // SAFETY: only asks for a number.
        let here = unsafe { GetCurrentThreadId() };
        let make = |style: WINDOW_STYLE| {
            // SAFETY: a call with valid arguments; the window belongs to this thread, which destroys it below. Nobody sees it.
            unsafe { CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, w!("Static"), w!(""), WS_POPUP | style, -3000, -3000, 10, 10, None, None, None, None) }
                .expect("a window is made")
        };
        assert_eq!(window_of(here), None);
        let made = [make(WINDOW_STYLE(0)), make(WS_VISIBLE | WS_DISABLED)];
        assert_eq!(window_of(here), None, "one is hidden, the other waits for one in front of it");
        let question = make(WS_VISIBLE);
        assert_eq!(window_of(here), Some(question));
        for window in made.into_iter().chain([question]) {
            // SAFETY: a window of this thread.
            unsafe { DestroyWindow(window) }.expect("it goes");
        }
        assert_eq!(window_of(here), None);
    }

    #[test]
    fn the_environment_answers_with_a_path_that_may_be_kept_and_with_nothing_for_one_that_may_not() {
        let said = |text: &str| answer_in(Some(OsStr::new(text)));
        assert_eq!(said(r"D:\Work\plans.json"), Some(Answer::Path { path: r"D:\Work\plans.json".into(), name: "plans.json".into() }));
        assert_eq!(said(r"D:\Work\"), Some(Answer::Path { path: r"D:\Work\".into(), name: "Work".into() }));
        // Set, but to something that no choice could give: the answer is that nothing was chosen, not that the window is to be shown.
        for no_good in ["Work", r"\Work", "D:\\a\nb", &format!(r"D:\{}", "x".repeat(LONGEST_PATH))] {
            assert_eq!(said(no_good), Some(Answer::Cancelled), "{no_good:?}");
        }
        assert_eq!(answer_in(None), None);
        assert_eq!(said(""), None, "empty is not set");
    }

    #[test]
    fn only_one_choice_is_open_at_a_time_and_the_next_one_is_told_who_has_it() {
        let first = Choosing::begin(1_000_001).expect("the place is free");
        assert_eq!(Choosing::begin(1_000_002).err(), Some(1_000_001));
        assert_eq!(CHOOSING.load(Ordering::SeqCst), 1_000_001);
        drop(first);
        assert_eq!(CHOOSING.load(Ordering::SeqCst), 0);
        assert!(Choosing::begin(1_000_002).is_ok(), "free again");
    }

    #[test]
    fn what_was_chosen_is_a_folder_only_when_something_was() {
        let path = r"D:\Work".to_owned();
        assert_eq!(Answer::Path { path: path.clone(), name: "Work".into() }.folder(), Some(KeptFolder { path, name: "Work".into() }));
        assert_eq!(Answer::Path { path: r"E:\".into(), name: String::new() }.folder().map(|folder| folder.name), Some("E:".into()));
        assert_eq!((Answer::Cancelled.folder(), Answer::Busy.folder()), (None, None));
    }

    #[test]
    fn a_window_that_nobody_is_choosing_in_is_not_waited_for() {
        let begin = Instant::now();
        bring_forward(u32::MAX);
        assert!(begin.elapsed() < OPENS_WITHIN / 10);
    }

    #[test]
    fn a_folder_is_looked_at_and_a_file_is_none() {
        let _com = ComGuard::apartment();
        let here = std::env::temp_dir().join(format!("wowos-folders-{}", std::process::id()));
        let (inner, file) = (here.join("My plans"), here.join("a.txt"));
        fs::create_dir_all(&inner).expect("the folder is made");
        fs::write(&file, "x").expect("the file is made");
        let look_at = |path: &Path| look(path.to_str().expect("a path in letters"));
        assert_eq!(look_at(&inner).map(|folder| folder.name), Some("My plans".into()));
        assert_eq!((look_at(&file), look_at(&here.join("gone")), look("My plans")), (None, None, None));
        let _ = fs::remove_dir_all(&here);
    }
}
