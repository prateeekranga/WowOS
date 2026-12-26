//! Moving the Windows taskbar out of the way and, above all, bringing it back.
//!
//! Two things hide it, and both are needed. Windows' own "automatically hide the taskbar" setting
//! hands its strip of the screen back to other windows. Making the bar fully transparent and deaf
//! to the pointer stops it sliding into view over the dock when the pointer reaches the bottom
//! edge. Nothing is injected into Explorer, and the bar is never destroyed, moved or resized.
//!
//! Before either is touched, a small file records how things were. Whoever finds that file later
//! puts things back and deletes it: this program on its way out, its guard after a crash, the
//! next start, or `--restore-taskbar` run by hand. [`restore`] is safe to call twice, and safe to
//! call when nothing was hidden.
//!
//! Everything here that asks Explorer a question waits for its answer, so call it from one
//! thread that is allowed to wait, never from the thread that draws.

use std::cell::Cell;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::mem::size_of;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::{CloseHandle, COLORREF, HWND, LPARAM, WAIT_TIMEOUT};
use windows::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_ERASE, RDW_FRAME, RDW_INVALIDATE, RedrawWindow};
use windows::Win32::System::Threading::{
    OpenProcess, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW,
    WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    ABE_LEFT, ABE_RIGHT, ABE_TOP, ABM_GETSTATE, ABM_GETTASKBARPOS, ABM_SETSTATE, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GWL_EXSTYLE, GetClassNameW, GetLayeredWindowAttributes, GetWindowLongPtrW,
    LAYERED_WINDOW_ATTRIBUTES_FLAGS, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW, WS_EX_LAYERED,
    WS_EX_TRANSPARENT,
};
use windows::core::{BOOL, PCWSTR, PWSTR, w};

use crate::geometry::PxRect;
use crate::{registry, settings, surface};

const RUN_ONCE: &str = r"Software\Microsoft\Windows\CurrentVersion\RunOnce";
const RUN_ONCE_NAME: &str = "WowOSRestoreTaskbar";

/// The auto-hide setting is asked about every this many calls to [`Takeover::keep`]; asking
/// means a round trip to Explorer, while looking at the bars' styles does not.
const ASK_EVERY: u32 = 5;

/// The side of the display the taskbar is docked to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edge {
    Left,
    Top,
    Right,
    Bottom,
}

/// Why the taskbar was left alone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Explorer has no taskbar right now; it may be starting.
    NoTaskbar,
    /// The taskbar is at the top or a side, where our own bar or the display's edge would clash with it.
    NotAtBottom,
    /// The note of how things were could not be written, so there would be no way back.
    NoRecord,
    /// Windows did not take the auto-hide setting.
    AutoHide,
    /// The bar would not turn transparent.
    Ghost,
}

impl Refusal {
    /// A short fixed name, for logs and for the interface to explain.
    pub fn name(self) -> &'static str {
        match self {
            Refusal::NoTaskbar => "no-taskbar",
            Refusal::NotAtBottom => "not-at-bottom",
            Refusal::NoRecord => "no-record",
            Refusal::AutoHide => "auto-hide",
            Refusal::Ghost => "ghost",
        }
    }
}

/// How things were before we touched them. Written to disk before the first change.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Marker {
    /// Whether "automatically hide the taskbar" was already on.
    pub auto_hide: bool,
    /// Whether the bar was already a layered window. Normally it is not.
    pub layered: bool,
    /// The process that hid the taskbar.
    pub pid: u32,
}

/// Whose hiding [`restore`] may undo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Whose {
    /// Anyone's. For the program that did the hiding, a start that finds an old record, and a
    /// person asking for their taskbar back.
    Anyone,
    /// Only what this process hid. For a guard, which must not undo the work of a copy started
    /// after the one it watched.
    Process(u32),
    /// Only what a copy that is no longer running hid. For the entry Windows runs at sign-in.
    Orphan,
}

/// What [`restore`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// Nothing was hidden, or it was not ours to put back.
    Nothing,
    /// Everything is as it was, and the record is gone.
    Restored,
    /// Something could not be put back yet; Explorer may be restarting. The record is kept, so
    /// trying again shortly is worthwhile.
    Incomplete,
}

pub fn marker_path() -> PathBuf {
    settings::machine_dir().join("taskbar-hidden.json")
}

/// Reads the record. A file that exists but cannot be understood still means "something was
/// hidden", and is read as the ordinary state of Windows: a taskbar that shows.
pub fn read_marker(path: &Path) -> Option<Marker> {
    let text = fs::read_to_string(path).ok()?;
    Some(serde_json::from_str(&text).unwrap_or_default())
}

/// Writes the record so that it survives a power cut. Fails if one is already there: an existing
/// record is older and therefore closer to the truth.
pub fn write_marker(path: &Path, marker: &Marker) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(serde_json::to_string(marker).unwrap_or_default().as_bytes())?;
    file.sync_all()
}

/// Replaces the record in one step, so that there is never a moment without one.
pub fn replace_marker(path: &Path, marker: &Marker) -> std::io::Result<()> {
    let fresh = path.with_extension("json.new");
    {
        let mut file = fs::File::create(&fresh)?;
        file.write_all(serde_json::to_string(marker).unwrap_or_default().as_bytes())?;
        file.sync_all()?;
    }
    fs::rename(&fresh, path)
}

/// The command Windows runs at the next sign-in if we never got to tidy up.
pub(crate) fn run_once_command(exe: &Path) -> String {
    format!("\"{}\" --restore-taskbar --orphaned", exe.display())
}

/// The taskbar's state flags with auto-hide switched on or off and every other flag kept.
pub(crate) fn with_auto_hide(state: u32, on: bool) -> u32 {
    if on { state | ABS_AUTOHIDE } else { state & !ABS_AUTOHIDE }
}

fn appbar_data() -> APPBARDATA {
    APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, ..Default::default() }
}

/// The main taskbar, if Explorer has one.
pub fn primary() -> Option<HWND> {
    // SAFETY: the class name is a literal.
    unsafe { FindWindowW(w!("Shell_TrayWnd"), PCWSTR::null()) }.ok().filter(|bar| !bar.0.is_null())
}

unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the vector passed by `bars`, alive for the whole enumeration.
    let list = unsafe { &mut *(data.0 as *mut Vec<HWND>) };
    let mut name = [0u16; 64];
    // SAFETY: the buffer is passed with its length.
    let length = unsafe { GetClassNameW(window, &mut name) }.max(0) as usize;
    let class = String::from_utf16_lossy(&name[..length.min(name.len())]);
    if class == "Shell_TrayWnd" || class == "Shell_SecondaryTrayWnd" {
        list.push(window);
    }
    true.into()
}

/// Every taskbar: the main one and one for each further display that shows one.
pub fn bars() -> Vec<HWND> {
    let mut list: Vec<HWND> = Vec::new();
    // SAFETY: the callback only runs during this call and `list` outlives it.
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut list as *mut _ as isize)) };
    list
}

/// Where the taskbars are that can be seen: the main one's and the others'.
pub fn in_sight() -> Vec<PxRect> {
    bars().into_iter().filter(|bar| surface::is_visible(*bar) && !is_ghost(*bar)).map(surface::bounds).collect()
}

/// Where the taskbar is docked and the rectangle it reports.
pub fn position() -> Option<(Edge, PxRect)> {
    primary()?;
    let mut data = appbar_data();
    // SAFETY: `data` is a properly sized APPBARDATA.
    if unsafe { SHAppBarMessage(ABM_GETTASKBARPOS, &mut data) } == 0 {
        return None;
    }
    let edge = match data.uEdge {
        ABE_LEFT => Edge::Left,
        ABE_TOP => Edge::Top,
        ABE_RIGHT => Edge::Right,
        _ => Edge::Bottom,
    };
    Some((edge, data.rc.into()))
}

/// Whether "automatically hide the taskbar" is on. `None` when there is no taskbar to ask.
pub fn auto_hide() -> Option<bool> {
    primary()?;
    let mut data = appbar_data();
    // SAFETY: `data` is a properly sized APPBARDATA.
    let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut data) } as u32;
    Some(state & ABS_AUTOHIDE != 0)
}

/// Switches "automatically hide the taskbar". Returns whether Windows now reports the wanted state.
pub fn set_auto_hide(on: bool) -> bool {
    let Some(bar) = primary() else {
        return false;
    };
    let mut data = appbar_data();
    data.hWnd = bar;
    // SAFETY: `data` is a properly sized APPBARDATA for both calls.
    unsafe {
        let state = SHAppBarMessage(ABM_GETSTATE, &mut data) as u32;
        data.lParam = LPARAM(with_auto_hide(state, on) as isize);
        SHAppBarMessage(ABM_SETSTATE, &mut data);
    }
    // The call reports success whatever happened, so look.
    auto_hide() == Some(on)
}

fn ex_style(bar: HWND) -> u32 {
    // SAFETY: a query on a window handle; a stale handle yields zero.
    unsafe { GetWindowLongPtrW(bar, GWL_EXSTYLE) as u32 }
}

/// The bar's opacity, if it has one set: 0 is invisible, 255 is solid.
fn alpha(bar: HWND) -> Option<u8> {
    let mut alpha = 255u8;
    let mut flags = LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
    // SAFETY: both out pointers are valid for the call.
    unsafe { GetLayeredWindowAttributes(bar, None, Some(&mut alpha), Some(&mut flags)) }.ok()?;
    flags.contains(LWA_ALPHA).then_some(alpha)
}

/// True when the bar is invisible and lets the pointer through: fully hidden by us.
pub fn is_ghost(bar: HWND) -> bool {
    let style = ex_style(bar);
    style & WS_EX_LAYERED.0 != 0 && style & WS_EX_TRANSPARENT.0 != 0 && alpha(bar) == Some(0)
}

/// True when the bar carries any trace of being hidden by us, even a partial one.
fn is_touched(bar: HWND) -> bool {
    let style = ex_style(bar);
    style & WS_EX_TRANSPARENT.0 != 0 || (style & WS_EX_LAYERED.0 != 0 && alpha(bar).is_some_and(|a| a < 255))
}

fn ghost(bar: HWND) -> bool {
    // SAFETY: style changes on a window handle; they fail harmlessly if the bar has gone.
    unsafe {
        SetWindowLongPtrW(bar, GWL_EXSTYLE, (ex_style(bar) | WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize);
        let _ = SetLayeredWindowAttributes(bar, COLORREF(0), 0, LWA_ALPHA);
    }
    is_ghost(bar)
}

fn unghost(bar: HWND, keep_layered: bool) {
    let style = ex_style(bar);
    // SAFETY: as in `ghost`.
    unsafe {
        if style & WS_EX_LAYERED.0 != 0 {
            let _ = SetLayeredWindowAttributes(bar, COLORREF(0), 255, LWA_ALPHA);
        }
        let mut cleared = style & !WS_EX_TRANSPARENT.0;
        if !keep_layered {
            cleared &= !WS_EX_LAYERED.0;
        }
        if cleared != style {
            SetWindowLongPtrW(bar, GWL_EXSTYLE, cleared as isize);
        }
        // A window that stops being layered is not repainted by itself.
        let _ = RedrawWindow(Some(bar), None, None, RDW_ERASE | RDW_INVALIDATE | RDW_FRAME | RDW_ALLCHILDREN);
    }
}

/// True when `pid` is a running copy of this very program.
fn is_running_copy(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    let Some(own) = std::env::current_exe().ok().and_then(|p| p.file_name().map(|n| n.to_string_lossy().to_lowercase())) else {
        return false;
    };
    // SAFETY: the handle is closed before returning; the buffer is as long as the length passed.
    unsafe {
        let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE, false, pid) else {
            return false;
        };
        let running = WaitForSingleObject(process, 0) == WAIT_TIMEOUT;
        let mut path = [0u16; 1024];
        let mut length = path.len() as u32;
        let named = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut length).is_ok();
        let _ = CloseHandle(process);
        let exe = String::from_utf16_lossy(&path[..length as usize]).to_lowercase();
        running && named && Path::new(&exe).file_name().is_some_and(|name| name.to_string_lossy() == own)
    }
}

/// The taskbar, hidden. Kept by the thread that hid it; give it back with [`Takeover::give_back`].
///
/// Dropping this does nothing on purpose: an unwinding panic is no moment for conversations
/// with Explorer, and the record on disk already guarantees the way back.
pub struct Takeover {
    original: Marker,
    passes: Cell<u32>,
}

/// Hides every taskbar. `exe` is the program Windows should run at the next sign-in to put
/// things back if we never get the chance.
///
/// Call [`restore`] with [`Whose::Anyone`] once at start-up before this, so that a record left
/// by a crash is honoured rather than mistaken for how things should be.
pub fn hide(exe: &Path) -> Result<Takeover, Refusal> {
    let Some((edge, _)) = position() else {
        return Err(Refusal::NoTaskbar);
    };
    if edge != Edge::Bottom {
        return Err(Refusal::NotAtBottom);
    }
    let all = bars();
    let Some(main) = primary() else {
        return Err(Refusal::NoTaskbar);
    };

    // The way back comes first. An existing record wins: it was written before any change.
    let path = marker_path();
    let original = match read_marker(&path) {
        // What it says about the taskbar stands, but the hiding is now ours to answer for: a
        // guard only undoes what the process it watches is on record as having done.
        Some(existing) if existing.pid != std::process::id() => {
            let ours = Marker { pid: std::process::id(), ..existing };
            if let Err(error) = replace_marker(&path, &ours) {
                log::error!("cannot take over the taskbar record: {error}");
                return Err(Refusal::NoRecord);
            }
            ours
        }
        Some(existing) => existing,
        None => {
            let now = Marker {
                auto_hide: auto_hide().unwrap_or(false),
                layered: ex_style(main) & WS_EX_LAYERED.0 != 0,
                pid: std::process::id(),
            };
            if let Err(error) = write_marker(&path, &now) {
                log::error!("cannot record the taskbar's state: {error}");
                return Err(Refusal::NoRecord);
            }
            now
        }
    };
    if !registry::write_string(RUN_ONCE, RUN_ONCE_NAME, &run_once_command(exe)) {
        log::warn!("cannot schedule a restore for the next sign-in; the other ways back remain");
    }

    if auto_hide() != Some(true) && !set_auto_hide(true) {
        restore(Whose::Anyone);
        return Err(Refusal::AutoHide);
    }
    let hidden = all.iter().filter(|bar| ghost(**bar)).count();
    if !is_ghost(main) {
        restore(Whose::Anyone);
        return Err(Refusal::Ghost);
    }
    log::info!("taskbar hidden ({hidden} of {} bars; auto-hide was {})", all.len(), if original.auto_hide { "on" } else { "off" });
    Ok(Takeover { original, passes: Cell::new(0) })
}

impl Takeover {
    /// Looks for anything that undid the hiding and does it again: a bar Explorer re-created or
    /// showed, a taskbar on a display that was just plugged in, a lost setting, a deleted
    /// record. Returns how many things it had to fix. Cheap enough to call every second.
    pub fn keep(&self) -> u32 {
        let mut fixed = 0;
        for bar in bars() {
            if !is_ghost(bar) && ghost(bar) {
                fixed += 1;
            }
        }
        let pass = self.passes.get();
        self.passes.set(pass.wrapping_add(1));
        if pass % ASK_EVERY == 0 {
            if auto_hide() == Some(false) && set_auto_hide(true) {
                fixed += 1;
            }
            let path = marker_path();
            if !path.exists() && write_marker(&path, &self.original).is_ok() {
                fixed += 1;
            }
        }
        fixed
    }

    /// Does everything again at once. For the moment Explorer announces a new taskbar.
    pub fn renew(&self) -> u32 {
        self.passes.set(0);
        self.keep()
    }

    /// Puts the taskbar back.
    pub fn give_back(self) -> Outcome {
        restore(Whose::Anyone)
    }
}

/// Puts the taskbar back the way the record says it was, then deletes the record. Without a
/// record it only makes sure no bar is left invisible.
pub fn restore(whose: Whose) -> Outcome {
    let path = marker_path();
    let marker = read_marker(&path);
    match (whose, &marker) {
        (Whose::Process(pid), Some(m)) if m.pid == pid => {}
        (Whose::Orphan, Some(m)) if !is_running_copy(m.pid) => {}
        (Whose::Anyone, _) => {}
        _ => return Outcome::Nothing,
    }

    let mut complete = true;
    let mut changed = false;
    // The setting first: a bar made visible while still set to hide would slide away again.
    if let Some(m) = &marker
        && auto_hide() != Some(m.auto_hide)
    {
        complete &= set_auto_hide(m.auto_hide);
        changed = true;
    }
    let keep_layered = marker.as_ref().is_some_and(|m| m.layered);
    for bar in bars() {
        if is_touched(bar) {
            unghost(bar, keep_layered);
            complete &= !is_touched(bar);
            changed = true;
        }
    }
    if !complete {
        return Outcome::Incomplete;
    }
    // Only now is it safe to forget.
    if marker.is_some() {
        if let Err(error) = fs::remove_file(&path) {
            log::warn!("cannot delete the taskbar record: {error}");
            return Outcome::Incomplete;
        }
        changed = true;
    }
    registry::delete_value(RUN_ONCE, RUN_ONCE_NAME);
    if changed { Outcome::Restored } else { Outcome::Nothing }
}

/// [`restore`], tried again for a while if Explorer is not ready. For moments when the taskbar
/// may not exist yet: sign-in, or just after Explorer was restarted.
pub fn restore_patiently(whose: Whose, tries: u32) -> Outcome {
    let mut outcome = Outcome::Incomplete;
    for attempt in 0..tries.max(1) {
        if attempt > 0 {
            std::thread::sleep(std::time::Duration::from_secs(1));
        }
        outcome = restore(whose);
        if outcome != Outcome::Incomplete {
            break;
        }
    }
    outcome
}

/// One line per bar, for looking at the machine without changing it.
pub fn describe() -> Vec<String> {
    let mut lines = vec![format!(
        "position={:?} auto-hide={:?} record={:?}",
        position(),
        auto_hide(),
        read_marker(&marker_path())
    )];
    for bar in bars() {
        let mut rect = windows::Win32::Foundation::RECT::default();
        // SAFETY: a query with a valid out pointer.
        let _ = unsafe { windows::Win32::UI::WindowsAndMessaging::GetWindowRect(bar, &mut rect) };
        lines.push(format!(
            "bar {:#x} main={} ex-style={:#x} alpha={:?} ghost={} rect={:?}",
            bar.0 as usize,
            Some(bar) == primary(),
            ex_style(bar),
            alpha(bar),
            is_ghost(bar),
            PxRect::from(rect)
        ));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scratch(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("wowos-test-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder.join("nested").join("taskbar-hidden.json")
    }

    #[test]
    fn auto_hide_changes_only_its_own_flag() {
        assert_eq!(with_auto_hide(0b10, true), 0b11);
        assert_eq!(with_auto_hide(0b11, false), 0b10);
        assert_eq!(with_auto_hide(0b01, true), 0b01);
        assert_eq!(with_auto_hide(0, false), 0);
    }

    #[test]
    fn the_record_survives_a_round_trip() {
        let path = scratch("round-trip");
        let marker = Marker { auto_hide: true, layered: false, pid: 4242 };
        write_marker(&path, &marker).expect("write");
        assert_eq!(read_marker(&path), Some(marker));
        let _ = fs::remove_dir_all(path.parent().and_then(Path::parent).expect("folder"));
    }

    #[test]
    fn an_existing_record_is_never_overwritten() {
        let path = scratch("first-wins");
        let first = Marker { auto_hide: false, layered: false, pid: 1 };
        write_marker(&path, &first).expect("write");
        // A second hide after a crash would see auto-hide already on; that must not become the truth.
        assert!(write_marker(&path, &Marker { auto_hide: true, layered: false, pid: 2 }).is_err());
        assert_eq!(read_marker(&path), Some(first));
        let _ = fs::remove_dir_all(path.parent().and_then(Path::parent).expect("folder"));
    }

    #[test]
    fn a_record_can_change_hands_without_losing_what_it_says() {
        let path = scratch("hands");
        write_marker(&path, &Marker { auto_hide: true, layered: false, pid: 1 }).expect("write");
        replace_marker(&path, &Marker { auto_hide: true, layered: false, pid: 2 }).expect("replace");
        assert_eq!(read_marker(&path), Some(Marker { auto_hide: true, layered: false, pid: 2 }));
        assert!(!path.with_extension("json.new").exists());
        let _ = fs::remove_dir_all(path.parent().and_then(Path::parent).expect("folder"));
    }

    #[test]
    fn a_damaged_record_means_a_taskbar_that_shows() {
        let path = scratch("damaged");
        fs::create_dir_all(path.parent().expect("folder")).expect("folder");
        fs::write(&path, "{ not json").expect("write");
        assert_eq!(read_marker(&path), Some(Marker::default()));
        assert!(!Marker::default().auto_hide);
        assert_eq!(read_marker(&path.with_file_name("absent.json")), None);
        let _ = fs::remove_dir_all(path.parent().and_then(Path::parent).expect("folder"));
    }

    #[test]
    fn the_sign_in_command_quotes_the_program() {
        assert_eq!(
            run_once_command(Path::new(r"C:\Program Files\WowOS\wowos.exe")),
            r#""C:\Program Files\WowOS\wowos.exe" --restore-taskbar --orphaned"#
        );
    }

    #[test]
    fn a_process_that_is_not_us_does_not_count_as_a_running_copy() {
        assert!(!is_running_copy(0));
        // The system's idle process and "System" are never a copy of this program.
        assert!(!is_running_copy(4));
        assert!(is_running_copy(std::process::id()));
    }
}
