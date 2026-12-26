//! Everything a surface can ask the core to do. The names and arguments are the interface's
//! contract; `ui/src/lib/mock/core.ts` implements the same list for the browser preview.
//!
//! A page is a web page and is not trusted: every number and string it sends is checked here.
//! A window it names must be one the tracker lists (`tracked`), an app it names must be one the
//! shell knows (`Shared::knows_app`), and a command that acts on another program's window or
//! starts a program runs on a worker thread of the runtime, never on the main thread. A
//! synchronous command runs on the main thread, one at a time, and so must not wait for a slow
//! job, a lock held across one, or the disk. What is handed to Windows to open or show (`opener.rs`)
//! is called on a thread of its own, and a plain command that does it answers at once. A setting
//! changes only through `Shared::change_settings` and the pins through `Shared::change_pins`, which
//! tell the pages and queue the write in one step under the state lock: two commands on two threads
//! cannot lose each other's change, and neither writes the file itself.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::com::ComGuard;
use wowos_shell::control::{self, Arrange, Behind, Chord};
use wowos_shell::dock_model::{self, ID_BIN, ID_DOWNLOADS, ID_FILES};
use wowos_shell::files::{self, FileHit};
use wowos_shell::folders::{self, Ask};
use wowos_shell::model::{GeneralSettings, KeptFolder, Rect, SaveStatus, Scheme, Settings, ShellState, WallpaperSource};
use wowos_shell::open_with::{self, Way};
use wowos_shell::radios::{self, Radio, Refusal};
use wowos_shell::status::{Command, MediaAction};
use wowos_shell::tracker::{AppSnapshot, Front, Snapshot, WindowSnapshot};
use wowos_shell::util::{hwnd, hwnd_id};
use wowos_shell::{actions, appearance, autostart, journal, settings};
use serde_json::Value;
use tauri::{Emitter, Manager, State, WebviewWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    IDOK, MB_DEFBUTTON2, MB_ICONWARNING, MB_OKCANCEL, MB_SETFOREGROUND, MB_TOPMOST, MessageBoxW,
};
use windows::core::HSTRING;

use crate::app_grid::AppEntry;
use crate::desk::TrialRefusal;
use crate::drops::Spot;
use crate::options::Mode;
use crate::overview::{self, Leave, Owner};
use crate::panels::{self, Anchor, Placement};
use crate::previews::{self, Place};
use crate::screens::seat_of;
use crate::slots::{Held, Refused, Slots};
use crate::store::{Shared, lock};
use crate::wallpapers::{SaveSize, WallpaperInfo};
use crate::{dry, finder, newest, opener, quick, settings_file, switcher};

type Core<'a> = State<'a, Arc<Shared>>;

fn running(shared: &Shared, id: &str) -> Option<AppSnapshot> {
    lock(&shared.snapshot).apps.iter().find(|a| a.meta.id == id).cloned()
}

fn is_running(shared: &Shared, id: &str) -> bool {
    lock(&shared.snapshot).apps.iter().any(|a| a.meta.id == id)
}

/// Hands something to the thread that watches the status of the computer.
pub(crate) fn status(shared: &Shared, command: Command) {
    if let Some(watcher) = lock(&shared.status).as_ref() {
        watcher.send(command);
    }
}

/// Asks before doing something that ends the session. Blocks until answered.
fn confirmed(title: &str, question: &str) -> bool {
    let (title, question) = (HSTRING::from(title), HSTRING::from(question));
    // SAFETY: the strings outlive the call.
    let answer = unsafe {
        MessageBoxW(None, &question, &title, MB_OKCANCEL | MB_ICONWARNING | MB_DEFBUTTON2 | MB_TOPMOST | MB_SETFOREGROUND)
    };
    answer == IDOK
}

// Which window a page means -----------------------------------------------------------------------

/// What a window number from a page comes to, judged against what the tracker sees.
#[derive(Debug, PartialEq, Eq)]
enum Target {
    Window(isize),
    /// A number that is not a window the tracker lists: made up, or a window that is gone.
    Stale,
    /// No window was named and nothing is in front.
    NoFront,
}

/// Pure part of `tracked`. A named window must be in the snapshot; none named means the window in
/// front, which must be in it too.
fn target_window(snapshot: &Snapshot, id: Option<i64>) -> Target {
    let named = match id {
        Some(id) => id,
        None => match snapshot.front.window.map(i64::try_from) {
            None => return Target::NoFront,
            Some(Err(_)) => return Target::Stale,
            Some(Ok(front)) => front,
        },
    };
    snapshot.window(named).map_or(Target::Stale, Target::Window)
}

/// The window a page means, looked up in what the tracker sees now, before anything is done.
/// Nothing is done for a number that is not one of them (the pages do not catch, so the command
/// still answers Ok): the number could be any, and 0xFFFF would reach every window of the
/// session. `None` names the window in front, which the menus' key items mean.
fn tracked(shared: &Shared, command: &str, id: Option<i64>) -> Option<HWND> {
    match target_window(&lock(&shared.snapshot), id) {
        Target::Window(window) => Some(hwnd(window)),
        Target::Stale => {
            log::debug!("{command}: not a window the shell lists; nothing done");
            None
        }
        Target::NoFront => {
            log::debug!("{command}: no window in front; nothing done");
            None
        }
    }
}

// State -----------------------------------------------------------------------------------------

#[tauri::command]
pub fn get_state(shared: Core) -> ShellState {
    shared.state()
}

/// Whether the dock's pins differ between the settings as read at the start of a call and the
/// same settings after a change. The earlier ones are put through the tidying that every change
/// ends with first, so that a list which only needed tidying is not taken for a change by the page.
/// Compared with what was read at the START of the call and not with what the shell holds at the
/// end: a pin made on another thread in between is not this call's.
fn pins_changed(before: &Settings, after: &Settings) -> bool {
    let mut baseline = before.clone();
    settings::sanitize(&mut baseline);
    baseline.dock.pins != after.dock.pins
}

/// What a change of the settings asks of the sign-in list: the new answer, when the change alters
/// `general.startAtLogin`. Judged on the result, as the pins are, and not on how the path was spelled:
/// the settings take `general.startAtLogin` and also other spellings of the same field.
fn sign_in_change(before: &Settings, after: &Settings) -> Option<bool> {
    (before.general.start_at_login != after.general.start_at_login).then_some(after.general.start_at_login)
}

/// What a page is told when it writes `general.inPlace` = yes. Only the person's Keep after the trial (`keep_taskbar_trial`) does that: a page
/// that could write it would skip the trial, and with it the way back for a computer that nobody has seen.
const IN_PLACE_REFUSED: &str = "general.inPlace is switched on by keeping the taskbar's trial (start_taskbar_trial), not by a setting";

/// Whether a change switches `general.inPlace` on. Judged on the result, as the pins are, and not on how the path was spelled. Switching it off
/// is the person's at any time and needs no question.
fn takes_place(before: &Settings, after: &Settings) -> bool {
    !before.general.in_place && after.general.in_place
}

/// The change to the sign-in list that `general.startAtLogin` asks for, made before the setting is.
/// Whether Windows may be asked is the library's to say, and it answers with a code that is passed
/// on as it is, for the page to word: it is not made up here. Safe mode and a profile folder never
/// touch the list.
fn change_sign_in(shared: &Shared, enabled: bool) -> Result<(), String> {
    let exe = std::env::current_exe().map_err(|_| autostart::REFUSED_REGISTRY.to_owned())?;
    autostart::change(enabled, &exe, shared.options.mode == Mode::Safe).map_err(str::to_owned)
}

/// Applies a change on the settings as they are NOW and puts the dock's pins back as they were just
/// before: the pre-check judged the pins on a copy made earlier, and a `pin_app` that finished in between
/// must not be undone by a request the gate let through. After this the pins are never a `set_setting`'s.
fn apply_keeping_pins(current: &mut Settings, path: &str, value: Value) -> Result<(), String> {
    let pins = current.dock.pins.clone();
    let result = settings::apply(current, path, value);
    current.dock.pins = pins;
    result
}

/// Changes the settings with `edit`, which leaves them tidied, and answers what they were just before and what they are just after,
/// as the state held them under its lock: for `after_change`, and so that what it compares is what this one change did.
fn changed(shared: &Shared, edit: impl FnOnce(&mut Settings)) -> (Settings, Settings) {
    let mut seen = None;
    shared.change_settings(|current| {
        let before = current.clone();
        edit(current);
        seen = Some((before, current.clone()));
    });
    seen.unwrap_or_default()
}

/// What follows a change of the settings besides what follows every change (the look and the desk): worked out from the settings as they
/// were just before and just after, so that it can be tested without a program.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Follows {
    /// Finding files was switched off.
    files_off: bool,
    /// What can be taken back changed.
    undo: bool,
    /// Some `wallpaper.*` setting changed.
    wallpaper: bool,
    /// Search was told to stop remembering what it opens.
    learn_off: bool,
    /// The person has decided anew about the Windows taskbar: one that is shown for now is no longer shown for that.
    taskbar: bool,
}

fn follows(before: &Settings, after: &Settings) -> Follows {
    Follows {
        files_off: before.search.files && !after.search.files,
        undo: before.undo != after.undo,
        wallpaper: before.wallpaper != after.wallpaper,
        learn_off: before.search.learn && !after.search.learn,
        taskbar: (before.general.hide_taskbar, before.general.in_place) != (after.general.hide_taskbar, after.general.in_place),
    }
}

/// Everything that has to follow a change of the settings, whichever command made it: one place, so that a command that
/// changes them in another way cannot forget one. `before` and `after` are the settings as they were just before the change and
/// just after it.
pub(crate) fn after_change(shared: &Arc<Shared>, before: &Settings, after: &Settings) {
    let follows = follows(before, after);
    // With finding files off the program holds no list of what was found.
    if follows.files_off {
        shared.finder.drop_set();
    }
    // What Search is used to open goes with the wish to have it remembered: the file is deleted on a thread of its own.
    if follows.learn_off {
        let held = shared.clone();
        let _ = on_thread("wowos-forget-used", move || held.used.forget());
    }
    // What can be taken back is told by `get_info`, which a page asks for again when it hears this.
    if follows.undo {
        let _ = shared.app.emit("info://changed", ());
    }
    if follows.taskbar {
        shared.desk.follow_settings();
    }
    // The worker of the wallpapers draws what is wanted, or puts back what was there, on a thread of its own.
    if follows.wallpaper {
        shared.wallpapers.asked(shared, &before.wallpaper, &after.wallpaper);
    }
    // Pins cannot change here, so no dock is built; the look thread lays the surfaces out and the desk compares its own copy,
    // both without this thread waiting for them.
    shared.nudge.poke();
    shared.desk.refresh();
}

/// Changes the settings with `edit` and lets all follow, for what changes them by itself and not for a page: an action, the worker of the
/// wallpapers.
pub(crate) fn make_change(shared: &Arc<Shared>, edit: impl FnOnce(&mut Settings)) {
    let (was, now) = changed(shared, edit);
    after_change(shared, &was, &now);
}

/// Whether a request says `wallpaper.source` = `drawn`, whatever the source is now and however it spells the path: judged on what `make`, the
/// request tried on a copy, makes of the settings with the source at `windows`, as the pins are judged on the result.
fn says_drawn(before: &Settings, make: impl FnOnce(&Settings) -> Result<Settings, String>) -> bool {
    let mut base = before.clone();
    base.wallpaper.source = WallpaperSource::Windows;
    make(&base).is_ok_and(|made| made.wallpaper.source == WallpaperSource::Drawn)
}

/// A page wrote `wallpaper.source` = `drawn` where it is that already, and nothing of the wallpaper changed, so the worker has heard nothing:
/// the person's click on the design that is chosen already.
fn chosen_again(before: &Settings, after: &Settings, says_drawn: bool) -> bool {
    says_drawn && before.wallpaper == after.wallpaper && after.wallpaper.source == WallpaperSource::Drawn
}

/// What follows a change that a page made, besides `after_change`: the click on the design that is chosen already (the worker decides by its
/// state whether it is a wish). Only `set_setting` and `change_settings` call it: the start of the program, a reset, Undo and an action write no
/// click.
fn after_choice(shared: &Arc<Shared>, before: &Settings, after: &Settings, says_drawn: bool) {
    if chosen_again(before, after, says_drawn) {
        shared.wallpapers.chosen_again(shared);
    }
}

#[tauri::command]
pub fn set_setting(shared: Core, path: String, value: Value) -> Result<(), String> {
    let began = std::time::Instant::now();
    // A trial on a copy: is the path a setting, is the value one it takes, and does the dock's list
    // of apps stay as it is? The real change is then made on the settings as they are at that moment.
    let before = shared.settings();
    let mut trial = before.clone();
    settings::apply(&mut trial, &path, value.clone())?;
    // The dock's apps change through `pin_app` and `move_dock_app`, which check what they are asked
    // to pin. Judged on the result, so that no way of spelling the path gets round it.
    if pins_changed(&before, &trial) {
        return Err("pins change through pin_app".into());
    }
    if takes_place(&before, &trial) {
        return Err(IN_PLACE_REFUSED.into());
    }
    // The pictures of a folder are there only after one was chosen (`choose_pictures`).
    settings_file::without_folder(&before, &trial, || shared.wallpaper_folder.has())?;
    if let Some(enabled) = sign_in_change(&before, &trial) {
        change_sign_in(&shared, enabled)?;
    }
    // Only where the source is `drawn` already can this be a click on the design that is chosen; every other write is spared the trial.
    let drawn = before.wallpaper.source == WallpaperSource::Drawn
        && says_drawn(&before, |base| {
            let mut made = base.clone();
            settings::apply(&mut made, &path, value.clone())?;
            Ok(made)
        });
    let (was, now) = changed(&shared, |current| {
        let _ = apply_keeping_pins(current, &path, value);
    });
    after_change(&shared, &was, &now);
    after_choice(&shared, &was, &now, drawn);
    log::debug!("set_setting {path}: {} ms", began.elapsed().as_millis());
    Ok(())
}

/// One change of a batch.
#[derive(serde::Deserialize)]
pub struct Change {
    path: String,
    value: Value,
}

/// The most changes one `change_settings` may carry: a page changes a few dozen at the most (a ready-made look), and the limit is only
/// there so that a page cannot make the core work through a list of any length.
const MOST_CHANGES: usize = 64;

/// What `changes` come to on a copy of the settings, or why the first one that cannot be made is refused: each is judged as `set_setting`
/// judges its change, with its words and codes, on what the ones before it have made of the copy. The sign-in setting is not one of a
/// batch either, because it changes only after Windows has been asked, one setting at a time. Nothing is done by this.
fn trial_of(before: &Settings, changes: &[Change]) -> Result<Settings, String> {
    if changes.is_empty() || changes.len() > MOST_CHANGES {
        return Err(format!("a change names 1 to {MOST_CHANGES} settings, not {}", changes.len()));
    }
    let mut trial = before.clone();
    for change in changes {
        let held = trial.clone();
        settings::apply(&mut trial, &change.path, change.value.clone())?;
        if pins_changed(&held, &trial) {
            return Err("pins change through pin_app".into());
        }
        if sign_in_change(&held, &trial).is_some() {
            return Err("general.startAtLogin changes through set_setting".into());
        }
        if takes_place(&held, &trial) {
            return Err(IN_PLACE_REFUSED.into());
        }
    }
    Ok(trial)
}

/// Makes `changes`, which `trial_of` has accepted, on the settings as they are now: all of them or none, and with the pins and the
/// sign-in setting as they are now, whatever happened to them since the trial, and with `general.inPlace` not switched on: the trial saw it on
/// and let a "yes" through as no change, and the person has switched it off since. False when none was made, which can only be because the
/// settings were not what the trial saw (a place in a list that is no longer there). With `what` the batch is kept in the journal, so that
/// one Undo takes it back; styles tried in a row keep the first earlier value (`journal::record`).
fn apply_all(current: &mut Settings, changes: &[Change], what: Option<journal::What>) -> bool {
    let mut next = current.clone();
    if !changes.iter().all(|change| settings::apply(&mut next, &change.path, change.value.clone()).is_ok()) {
        return false;
    }
    (next.dock.pins, next.general.start_at_login) = (current.dock.pins.clone(), current.general.start_at_login);
    next.general.in_place &= current.general.in_place;
    if let Some(what) = what {
        let names: Vec<String> = changes.iter().map(|change| change.path.clone()).collect();
        journal::record(current, &mut next, what, &names);
    }
    *current = next;
    true
}

/// Several settings at once: all of them or none, one message to the pages and one write. A ready-made look and a page that sets
/// several together use it. `undo` is `style` for a look that the person may try one after the other and take back with one Undo, and
/// nothing for the rest: a look is never kept in the journal unless it is asked to be.
#[tauri::command]
pub fn change_settings(shared: Core, changes: Vec<Change>, undo: Option<String>) -> Result<(), String> {
    let began = std::time::Instant::now();
    let what = match undo.as_deref() {
        None => None,
        Some(word) => Some(journal::What::of_word(word).ok_or_else(|| "undo is style, or it is not said".to_owned())?),
    };
    let before = shared.settings();
    let trial = trial_of(&before, &changes)?;
    settings_file::without_folder(&before, &trial, || shared.wallpaper_folder.has())?;
    let drawn = before.wallpaper.source == WallpaperSource::Drawn && says_drawn(&before, |base| trial_of(base, &changes));
    let mut made = false;
    let (was, now) = changed(&shared, |current| made = apply_all(current, &changes, what));
    after_change(&shared, &was, &now);
    after_choice(&shared, &was, &now, made && drawn);
    log::debug!("change_settings of {}: {} ms", changes.len(), began.elapsed().as_millis());
    if made { Ok(()) } else { Err("the settings changed while this was judged; nothing was changed".into()) }
}

/// Puts the named settings at their usual values, all or none, and leaves it to be taken back. The names are those of the table; those
/// that a page does not reset (the dock's pins, what starts at sign-in) are refused.
#[tauri::command]
pub fn reset_settings(shared: Core, paths: Vec<String>) -> Result<(), String> {
    // Judged on a copy first: a refusal is said before anything changes.
    journal::reset(&mut shared.settings(), &paths)?;
    let (was, now) = changed(&shared, |current| {
        let _ = journal::reset(current, &paths);
    });
    after_change(&shared, &was, &now);
    Ok(())
}

/// Takes back the last reset: each setting that still has the value the reset gave it goes back, and one that was changed since stays.
/// With nothing to take back nothing happens, and that is no error.
#[tauri::command]
pub fn undo_settings(shared: Core) {
    let (was, now) = changed(&shared, journal::undo);
    after_change(&shared, &was, &now);
}

// Panels ----------------------------------------------------------------------------------------

#[tauri::command]
pub fn open_panel(window: WebviewWindow, shared: Core, request: Value, anchor: Anchor) -> Result<u32, String> {
    let from = window.hwnd().map_err(|e| e.to_string())?;
    // The hub shows the volume, the brightness, the network and the radios, which are read afresh each time it
    // opens, and not as they were at the last change: they may have been moved elsewhere since.
    if panels::kind_of(&request) == panels::HUB {
        status(&shared, Command::Refresh);
    }
    shared.previews.close(&shared);
    Ok(shared.panels.open(&shared, window.label(), from, request, anchor))
}

#[tauri::command]
pub fn panel_ready(shared: Core, token: u32, width: f64, height: f64, pad: f64) -> Placement {
    shared.panels.ready(&shared, token, width, height, pad)
}

/// The page has turned the Control Hub to its other page by a tab.
#[tauri::command]
pub fn panel_page(shared: Core, token: u32, page: panels::Page) {
    shared.panels.turned(&shared, token, page);
}

#[tauri::command]
pub fn panel_close(shared: Core, token: u32, value: Option<String>) {
    shared.panels.close(&shared, Some(token), value.as_deref());
}

#[tauri::command]
pub fn close_panel(shared: Core) {
    shared.panels.close(&shared, None, None);
}

#[tauri::command]
pub fn set_hit_regions(window: WebviewWindow, shared: Core, regions: Vec<Rect>) {
    if window.label() == "dock" {
        shared.pointer.set_regions(regions);
    }
}

/// The pointer has come to rest on the icon of an app that has windows. `icon` is where it is in the dock's page.
#[tauri::command]
pub fn show_previews(window: WebviewWindow, shared: Core, id: String, icon: Rect) {
    if window.label() == "dock"
        && let Ok(dock) = window.hwnd()
    {
        shared.previews.open(&shared, dock, &id, &icon);
    }
}

/// The previews' page has drawn what `previews://show` asked for. `places` are the parts of it that it left free for the
/// windows' pictures.
#[tauri::command]
pub fn previews_ready(window: WebviewWindow, shared: Core, token: u64, width: f64, height: f64, pad: f64, places: Vec<Place>) -> Placement {
    if window.label() != previews::LABEL {
        return Placement { backdrop: None };
    }
    shared.previews.ready(&shared, token, width, height, pad, &places)
}

/// The page of the App Switcher has drawn what `switcher://show` asked for and says how large it is. The answer is none when it is over by now.
#[tauri::command]
pub fn switcher_ready(window: WebviewWindow, shared: Core, token: u64, width: f64, height: f64, pad: f64) -> Placement {
    if window.label() != switcher::LABEL {
        return Placement { backdrop: None };
    }
    shared.switcher.ready(&shared, token, width, height, pad)
}

/// The pointer is on an icon of the App Switcher, or has clicked it (`go`).
#[tauri::command]
pub fn switcher_pick(window: WebviewWindow, shared: Core, id: String, go: bool) {
    if window.label() == switcher::LABEL {
        shared.switcher.pick(shared.inner(), &id, go);
    }
}

/// The page of Quick Preview has drawn what `quick://show` asked for. The answer is none when something else is to be shown by now.
#[tauri::command]
pub fn quick_ready(window: WebviewWindow, shared: Core, token: u64, width: f64, height: f64, pad: f64) -> Option<Placement> {
    if window.label() != quick::LABEL {
        return None;
    }
    shared.quick.ready(&shared, token, width, height, pad)
}

/// What the person or the page wants done with the file that Quick Preview shows: `close` the preview, `open` the file, or show the file
/// in another way, because the web engine has `refused` to. When it cannot be opened the dock says so, with the name of the file.
#[tauri::command]
pub async fn quick_act(window: WebviewWindow, shared: Core<'_>, token: u64, act: String) -> Result<(), String> {
    let shared: Arc<Shared> = shared.inner().clone();
    if window.label() != quick::LABEL {
        return Err("only for Quick Preview".into());
    }
    match act.as_str() {
        "close" => shared.quick.close(&shared),
        "refused" => shared.quick.refused(&shared, token),
        "open" => {
            let hit = shared.quick.pick(token).ok_or("stale")?;
            let lister = shared.quick.lister();
            shared.quick.close(&shared);
            // A page that listed the file has done its work, and goes as it does when the file is opened from there.
            let mut at = ID_FILES.to_owned();
            if lister == Some(quick::PANEL) {
                at = shared.newest.at();
                shared.panels.close(&shared, None, None);
            } else if lister.is_some() {
                shared.finder.drop_set();
                shared.overlays.leave_all(&shared);
            }
            open_shown("quick_act", shared, at, hit, false).await?;
        }
        _ => return Err(format!("unknown act: {act}")),
    }
    Ok(())
}

/// Shows a file that the asking page lists in Quick Preview: one that Search has found, or one of the newest of a folder. It is named by
/// (set, row), as for opening it, and the page keeps the keyboard. With none named the preview is put away. When it has gone, whoever put it
/// away, the page is told by `quick://closed`, with the `ask` that it sent last. Rejects `stale` (not the kept list, or not a row of it).
///
/// A plain command, so that the files are shown in the order in which the person went along them.
#[tauri::command]
pub fn preview_file(window: WebviewWindow, shared: Core, ask: f64, set: Option<f64>, row: Option<f64>) -> Result<(), &'static str> {
    let page = match window.label() {
        quick::SEARCH => quick::SEARCH,
        quick::PANEL => quick::PANEL,
        _ => return Err("only for a page that lists files"),
    };
    let named = set.and_then(finder::whole).zip(row.and_then(finder::whole));
    let hit = named.and_then(|(set, row)| if page == quick::PANEL { shared.newest.pick(set, row) } else { shared.finder.pick(set, row) });
    let Some(hit) = hit else {
        shared.quick.close_listed(&shared, page);
        return if set.is_none() { Ok(()) } else { Err("stale") };
    };
    let window = hwnd_id(window.hwnd().map_err(|_| "failed")?);
    shared.quick.show_listed(&shared, quick::Lister { page, window, ask }, hit);
    Ok(())
}

/// Shows the windows of one app as pictures, to choose from.
#[tauri::command]
pub fn show_windows(window: WebviewWindow, shared: Core, id: String) -> Result<(), String> {
    let Some(app) = shared.dock_app(&id).filter(|_| is_running(&shared, &id)) else { return Ok(()) };
    shared.overview.toggle(&shared, Some(app.into()), display_of(&shared, &window))
}

/// The page of that view has laid out the windows it was told of. `places` are the parts of it that it left free for their pictures.
#[tauri::command]
pub fn overview_places(window: WebviewWindow, shared: Core, token: u64, places: Vec<Place>) {
    if window.label() == overview::LABEL {
        shared.overview.places(&shared, token, &places);
    }
}

/// A window was chosen in that view.
#[tauri::command(async)]
pub fn overview_pick(shared: Core, id: i64) {
    note_thread("overview_pick");
    match tracked(&shared, "overview_pick", Some(id)) {
        Some(window) => shared.overview.pick(&shared, hwnd_id(window)),
        // It has just gone.
        None => shared.overlays.leave(&shared, overview::LABEL, Leave::Back),
    }
}

/// A place in the dock where a folder can stay: in front of the kept folder `before`, or behind them all.
#[derive(Debug, serde::Deserialize)]
pub struct FolderPlace {
    before: Option<String>,
}

/// The dock's page says which of its items is where something is being dragged, in answer to `dock://files`: `ask` is the
/// number of the question, `id` null for none, and `words` what Windows shows beside the pointer when an app takes files,
/// with `%1` for its name. The core cannot read the page's list of words, so they come along. In the place of an item it can
/// be a `place` for the folders that are dragged.
#[tauri::command]
pub fn files_aim(window: WebviewWindow, shared: Core, ask: u64, id: Option<String>, place: Option<FolderPlace>, words: String) {
    if window.label() == "dock" {
        let item = id.filter(|id| shared.in_dock(id)).map(Spot::Item);
        shared.drops.answer(ask, item.or_else(|| place.map(|place| Spot::Place(place.before))), &words);
    }
}

// Apps and windows ------------------------------------------------------------------------------

// Starting programs -------------------------------------------------------------------------------

/// How many starts may be under way at once. A start ends in `ShellExecute`, which can wait a long
/// time for a program on a share that has gone away, and each waits on a thread of its own; past this
/// many the next is dropped, so that programs that hang cannot use up threads without end. A start that
/// has not come back after three minutes is given up (`slots.rs`), so that four that hang cannot refuse
/// every later one for as long as the program lives.
const MOST_STARTS: usize = 4;

/// The places of the starts, one for each app.
static STARTS: Slots = Slots::new("starts", MOST_STARTS);

/// New starts that Windows refused. For the report.
static STARTS_FAILED: AtomicU64 = AtomicU64::new(0);

/// What the starts have done, for the report: under way now, dropped for want of a place, places given
/// up, and starts that failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StartCounts {
    pub under_way: usize,
    pub dropped: u64,
    pub abandoned: u64,
    pub failed: u64,
}

pub fn starts() -> StartCounts {
    StartCounts {
        under_way: STARTS.under_way(),
        dropped: STARTS.dropped(),
        abandoned: STARTS.abandoned(),
        failed: STARTS_FAILED.load(Ordering::Relaxed),
    }
}

/// A place for a start of `id`, or the reason in the log, which names no app: an id is often the path
/// of a program.
fn place_for(id: &str) -> Option<Held> {
    match STARTS.take(id) {
        Ok(place) => Some(place),
        Err(Refused::Same) => {
            log::debug!("a start of this app is still under way; nothing done");
            None
        }
        Err(Refused::Full) => {
            log::info!("{MOST_STARTS} programs are being started and have not answered yet; this start was not made");
            None
        }
    }
}

/// Starts an app that has no window yet. The decisions are made here, on the calling worker; the
/// waiting is not (see `hand_over`).
///
/// One gate, here, for every way in: the app must be one the shell knows, and must not already be
/// starting (two clicks on two workers cannot both pass `begin_launch`). The order matters: the
/// gate comes first, so that `describe` never sees an id that did not pass it; and the place among the
/// starts under way comes before the mark that makes the icon bounce, so that a start that is dropped
/// leaves no mark behind (and cannot take away the mark of the start that holds the place).
fn start(shared: &Arc<Shared>, id: &str) {
    if !shared.knows_app(id) {
        log::debug!("not starting an app the shell does not know");
        return;
    }
    let Some(place) = place_for(id) else { return };
    if !shared.begin_launch(id) {
        log::debug!("an app is already starting");
        return;
    }
    // The click was judged on a window that was not there. If the window has come since (an earlier
    // start that was just then showing it), the app is up: starting it again could make a second copy.
    if is_running(shared, id) {
        shared.cancel_launch(id);
        log::debug!("an app that has come up meanwhile is not started again");
        return;
    }
    hand_over(shared, id, place, true);
}

/// Asks a running app for another window.
fn new_window(shared: &Arc<Shared>, id: &str) {
    let Some(place) = place_for(id) else { return };
    hand_over(shared, id, place, false);
}

/// Does the rest of a start on a thread of its own, which holds `place` until it is done. The call
/// into Windows that starts a program can wait a long time (a program on a share that has gone away,
/// a handler that hangs), and a worker of the runtime that waited with it would be one fewer for every
/// other command; the thread is the only one that waits.
fn hand_over(shared: &Arc<Shared>, id: &str, place: Held, new_start: bool) {
    let (work, work_id) = (shared.clone(), id.to_owned());
    let spawned = thread::Builder::new().name("wowos-start".into()).spawn(move || {
        let _place = place;
        started(&work, &work_id, new_start);
    });
    if let Err(error) = spawned {
        // The closure is gone with the place it held. Nothing was started: the icon must not bounce.
        log::warn!("could not start a thread for starting an app: {error}");
        if new_start {
            shared.cancel_launch(id);
            shared.rebuild();
        }
    }
}

/// The work of a start, on its own thread, which has no COM and sets up its own: the apartment that
/// `ShellExecuteExW` is documented to want.
fn started(shared: &Shared, id: &str, new_start: bool) {
    note_thread("start");
    let _com = ComGuard::for_shell_execute();
    stall_start();
    let meta = shared.describe(id);
    if new_start {
        shared.rebuild();
    }
    // A dry run has gone as far as a real one would, up to the call into Windows.
    if dry::would(if new_start { "start an app" } else { "open another window of an app" }) {
        if new_start {
            // Nothing will come up to end the bounce: it ends now.
            shared.cancel_launch(id);
            shared.rebuild();
        }
        return;
    }
    let Err(code) = open_app(shared, &meta) else { return };
    // A person who says no when Windows asks (for an administrator's consent) has ended the start
    // themselves: it is no failure, and there is nothing to tell them.
    let declined = code == control::DECLINED;
    if declined {
        log::debug!("the start of an app was declined when Windows asked about it");
    } else if new_start {
        STARTS_FAILED.fetch_add(1, Ordering::Relaxed);
        log::warn!("could not start an app");
        log::debug!("the start of an app failed with error {code}");
    } else {
        log::debug!("could not open another window of an app");
        log::debug!("the request for another window failed with error {code}");
    }
    if new_start {
        // The icon stops bouncing at once and the next click tries again.
        shared.cancel_launch(id);
        shared.rebuild();
        if !declined {
            // Windows shows no box of its own for a failed start (the call is made with no UI): the dock says it.
            tell_start_failed(shared, id, &meta.name, false);
        }
    }
}

/// Opens files with an app, which is what dropping them on its icon asks for. It waits on a thread of its own, as a start
/// does, and takes a place among the starts; but every drop has one of its own, because what was dropped a moment ago must not
/// keep this from being opened. Unlike a start that found no place, one that is not made is said: the person let go of
/// something and would wait for it.
pub(crate) fn open_files(shared: &Arc<Shared>, id: &str, way: Way, paths: Vec<String>) {
    static DROPS: AtomicU64 = AtomicU64::new(0);
    let name = shared.describe(id).name;
    let Ok(place) = STARTS.take(&format!("files {}", DROPS.fetch_add(1, Ordering::Relaxed))) else {
        log::info!("{MOST_STARTS} programs are being started and have not answered yet; what was dropped was not opened");
        tell_start_failed(shared, id, &name, true);
        return;
    };
    // An app that is up has a window already, which would never end the bounce of its icon.
    let new_start = !is_running(shared, id) && shared.begin_launch(id);
    let (work, work_id, work_name) = (shared.clone(), id.to_owned(), name.clone());
    let spawned = thread::Builder::new().name("wowos-start".into()).spawn(move || {
        let _place = place;
        opened(&work, &work_id, &work_name, &way, paths, new_start);
    });
    if let Err(error) = spawned {
        log::warn!("could not start a thread for opening files with an app: {error}");
        if new_start {
            shared.cancel_launch(id);
            shared.rebuild();
        }
        tell_start_failed(shared, id, &name, true);
    }
}

/// The work of `open_files`, on its own thread.
fn opened(shared: &Shared, id: &str, name: &str, way: &Way, paths: Vec<String>, new_start: bool) {
    note_thread("open_files");
    let _com = ComGuard::for_shell_execute();
    stall_start();
    let paths = open_with::follow_shortcuts(paths);
    if new_start {
        shared.rebuild();
    }
    let ended = if dry::would("open files with an app") { Err(None) } else { open_with::open(way, &paths).map_err(Some) };
    let Err(code) = ended else { return };
    if new_start {
        shared.cancel_launch(id);
        shared.rebuild();
    }
    match code {
        // A dry run, or a person who said no when Windows asked: nothing failed.
        None | Some(control::DECLINED) => {}
        Some(code) => {
            STARTS_FAILED.fetch_add(1, Ordering::Relaxed);
            log::warn!("could not open what was dropped with the app it was dropped on");
            log::debug!("opening files with an app failed with error {code}");
            tell_start_failed(shared, id, name, true);
        }
    }
}

/// Starts an app the way its entry in the list of installed apps says to, which keeps the
/// shortcut's own arguments and folder; failing that, by its identifier or program file. The error
/// number of the last try when none worked.
fn open_app(shared: &Shared, meta: &wowos_shell::tracker::AppMeta) -> Result<(), u32> {
    let listed = shared.listed(&meta.id);
    control::start_app(listed.as_ref().map(|entry| entry.launch.as_str()), meta.aumid.as_deref(), meta.exe.as_deref())
}

/// The payload of `dock://start-failed`: which item the dock has to say did not start, or, with `files`, did not open
/// what was dropped on it.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize)]
pub struct StartFailed {
    pub id: String,
    pub name: String,
    pub files: bool,
}

/// Tells the dock's page that a start did not happen, with the name the dock shows for it. Never logged.
fn tell_start_failed(shared: &Shared, id: &str, name: &str, files: bool) {
    shared.pointer.begin_saying();
    let payload = StartFailed { id: id.to_owned(), name: name.to_owned(), files };
    let _ = shared.app.emit_to("dock", "dock://start-failed", payload);
}

/// Development builds only: `WOWOS_START_STALL=<seconds>` makes every start wait that long on its own
/// thread before it asks Windows, as a program on a share that has gone away would make it, so that
/// a test can see that nothing else waits with it and that no more than `MOST_STARTS` are let in.
#[cfg(debug_assertions)]
fn stall_start() {
    if let Some(seconds) = std::env::var("WOWOS_START_STALL").ok().and_then(|text| text.trim().parse::<u64>().ok()) {
        log::debug!("start: held for {seconds} s by the test hook");
        thread::sleep(std::time::Duration::from_secs(seconds.min(600)));
    }
}

#[cfg(not(debug_assertions))]
fn stall_start() {}

// The commands that act on other programs' windows or start programs are asynchronous: they run
// on a worker thread of the runtime and not on the main thread, which must never wait for another
// program. The library refuses a window that Windows has already marked as not responding, which
// keeps a hung program from using up the workers; a start, which has no window to judge by, hands
// its waiting to a thread of its own (`hand_over`).

/// Development builds write down which thread an asynchronous command runs on, so that a test can
/// see that none of them runs on the main thread. Release builds write nothing.
#[cfg(debug_assertions)]
pub(crate) fn note_thread(command: &str) {
    log::debug!("{command}: runs on thread {:?}", thread::current().name().unwrap_or("unnamed"));
}

#[cfg(not(debug_assertions))]
pub(crate) fn note_thread(_command: &str) {}

/// What asking for an app that is running does.
#[derive(Debug, PartialEq, Eq)]
enum Forward {
    /// This window of it comes forward, and back from the taskbar if it was minimised.
    Show(isize),
    /// This window, the only one it has, is minimised.
    Minimize(isize),
}

/// What to do when an app that is running is asked for. Asked for by name, in Search, in the App Grid or in a
/// menu, it comes forward: the window of it that was used last, and the one in front stays there. A `click` on
/// its icon in the dock does the same, except when the app is in front already where the person can see
/// it: then it steps to the app's next window, or minimises the only one if the settings say so (`minimize`).
/// `last_used` picks the window nearest the front. None for an app without windows.
fn forward(
    app: &AppSnapshot,
    front: &Front,
    click: bool,
    minimize: bool,
    last_used: impl FnOnce(&[isize]) -> Option<isize>,
) -> Option<Forward> {
    let windows: Vec<isize> = app.windows.iter().map(|w| w.id).collect();
    // A minimised window can be the one in front (a program started minimised has the keyboard all the same).
    // Nobody sees it, so for a click the app is not in front: it comes back.
    match app.windows.iter().position(|w| Some(w.id) == front.window && !w.minimized) {
        Some(at) if click && windows.len() > 1 => Some(Forward::Show(windows[(at + 1) % windows.len()])),
        Some(at) if click && minimize => Some(Forward::Minimize(windows[at])),
        Some(at) => Some(Forward::Show(windows[at])),
        None => last_used(&windows).map(Forward::Show),
    }
}

/// Brings an app forward, or starts it. `click` is true for a click on its icon in the dock, which does more when
/// the app is in front already (see `forward`); every other caller leaves it out.
#[tauri::command(async)]
pub fn activate_app(shared: Core, id: String, click: Option<bool>) {
    note_thread("activate_app");
    if !activate_app_now(shared.inner(), &id, click == Some(true)) {
        start(shared.inner(), &id);
    }
}

/// What `activate_app` does with an app that is running, for the App Switcher too, which brings one forward the same way and never starts one.
/// Returns whether it is running. Run it off the interface thread.
pub(crate) fn activate_app_now(shared: &Arc<Shared>, id: &str, click: bool) -> bool {
    // Clicking another app is clicking away from any open menu.
    shared.panels.close(shared, None, None);
    shared.overlays.leave_all(shared);
    shared.previews.close(shared);
    let (app, front) = {
        let snapshot = lock(&shared.snapshot);
        (snapshot.apps.iter().find(|a| a.meta.id == id).cloned(), snapshot.front.clone())
    };
    let Some(app) = app else { return false };
    let minimize = shared.settings().dock.minimize_on_click;
    match forward(&app, &front, click, minimize, control::frontmost_of) {
        Some(Forward::Show(window)) => {
            if !control::activate(hwnd(window)) {
                log::debug!("activate_app: the window would not come forward");
            }
        }
        Some(Forward::Minimize(window)) => {
            if !dry::would("minimize an app") {
                control::minimize(hwnd(window));
            }
        }
        None => {}
    }
    true
}

#[tauri::command(async)]
pub fn launch_app(shared: Core, id: String) {
    note_thread("launch_app");
    shared.panels.close(&shared, None, None);
    shared.overlays.leave_all(&shared);
    shared.previews.close(&shared);
    if running(&shared, &id).is_some() {
        // A new window of a running app.
        new_window(shared.inner(), &id);
    } else {
        start(shared.inner(), &id);
    }
}

#[tauri::command(async)]
pub fn activate_window(shared: Core, id: i64) {
    note_thread("activate_window");
    shared.panels.close(&shared, None, None);
    shared.overlays.leave_all(&shared);
    shared.previews.close(&shared);
    if let Some(window) = tracked(&shared, "activate_window", Some(id))
        && !control::activate(window)
    {
        log::debug!("activate_window: the window would not come forward");
    }
}

#[tauri::command]
pub fn minimize_window(shared: Core, id: i64) {
    if let Some(window) = tracked(&shared, "minimize_window", Some(id))
        && !dry::would("minimize a window")
    {
        control::minimize(window);
    }
}

#[tauri::command]
pub fn close_window(shared: Core, id: i64) {
    if let Some(window) = tracked(&shared, "close_window", Some(id))
        && !dry::would("close a window")
    {
        control::close(window);
    }
}

// Force Quit ------------------------------------------------------------------------------------

/// The words of the Force Quit question. The question is asked by the core, in a window of its
/// own, and the core cannot read the pages' string table, so the page sends the words with the
/// command (`ui/src/lib/force-quit.ts`). `shared` keeps the literal `{others}` for the core to fill.
#[derive(serde::Deserialize)]
pub struct ForceWords {
    title: String,
    question: String,
    shared: String,
}

const NO_WORDS: &str = "Force Quit needs the words of its question";

/// The most characters of each part of the question that a window is given.
const MOST_TITLE: usize = 80;
const MOST_QUESTION: usize = 300;
const MOST_SHARED: usize = 300;
/// The most characters of the sentence about the other apps, after the names are put in.
const MOST_SENTENCE: usize = 600;

impl ForceWords {
    /// Words that are missing or empty cannot make a question, and the core will not end a program
    /// without asking one. Empty is judged on what would be shown: each part as it is cut to the size a
    /// window is given (a text whose letters all lie past the cut shows nothing), and text with no letter
    /// or digit in it shows nothing that a person could read (see `is_blank`).
    fn check(&self) -> Result<(), String> {
        let shown = [clip(&self.title, MOST_TITLE), clip(&self.question, MOST_QUESTION), clip(&self.shared, MOST_SHARED)];
        if shown.iter().any(|text| is_blank(text)) {
            return Err(NO_WORDS.into());
        }
        Ok(())
    }
}

/// Whether a Force Quit question is open. One at a time: a second request while it is, is dropped.
static FORCE_ASKING: AtomicBool = AtomicBool::new(false);

/// Whether a Force Quit question is open now. For the report.
pub fn force_asking() -> bool {
    FORCE_ASKING.load(Ordering::Acquire)
}

/// The right to ask the question. It gives itself back when dropped, wherever that happens: when
/// the thread that asked ends, when the thread could not be started (the closure that holds this
/// is dropped unrun), or when it panics. A flag cleared by hand at the end of the work would stay
/// set in any of those, and Force Quit would then never ask again.
struct Asking(&'static AtomicBool);

impl Asking {
    fn begin(flag: &'static AtomicBool) -> Option<Asking> {
        // The guard is built only when this call won the flag: a guard built and dropped by a
        // refused call would clear the flag of the question that is open.
        if flag.swap(true, Ordering::AcqRel) { None } else { Some(Asking(flag)) }
    }
}

impl Drop for Asking {
    fn drop(&mut self) {
        self.0.store(false, Ordering::Release);
    }
}

/// Ends an app's windows, politely or, after a question, by ending its processes.
///
/// Without `force` every window of the app is asked to close, as Quit does. With `force` the
/// page must have sent the words of the question, and the work is done on a thread of its own:
/// the question blocks, and finding out what stands behind a window calls into other programs.
/// `quit_app` itself only checks its arguments and starts that thread.
#[tauri::command]
pub fn quit_app(shared: Core, id: String, force: bool, words: Option<ForceWords>) -> Result<(), String> {
    if !force {
        if let Some(app) = running(&shared, &id)
            && !dry::would("quit an app")
        {
            app.windows.iter().for_each(|w| control::close(hwnd(w.id)));
        }
        return Ok(());
    }
    // Before anything else, whether the app runs or not: a call without the words is a wrong call.
    let words = words.ok_or_else(|| NO_WORDS.to_owned())?;
    words.check()?;
    if !is_running(&shared, &id) {
        return Ok(());
    }
    // After the words were judged and the app was found running: what a real one would do next is ask
    // the question and end processes, none of which a dry run does.
    if dry::would("quit an app") {
        return Ok(());
    }
    let Some(asking) = Asking::begin(&FORCE_ASKING) else {
        log::debug!("force quit: a question is already open");
        return Ok(());
    };
    let shared: Arc<Shared> = shared.inner().clone();
    thread::Builder::new()
        .name("wowos-force-quit".into())
        .spawn(move || {
            let _asking = asking;
            force_quit(&shared, &id, &words);
        })
        .map(drop)
        .map_err(|e| e.to_string())
}

/// What stands behind each of some windows, asked of Windows now.
fn look_behind(windows: &[WindowSnapshot]) -> Vec<(isize, Behind)> {
    windows.iter().map(|w| (w.id, control::process_behind(hwnd(w.id)))).collect()
}

/// The characters that are letters to the rules of the text standard and draw nothing: the Hangul fillers.
const FILLERS: [char; 4] = ['\u{115F}', '\u{1160}', '\u{3164}', '\u{FFA0}'];

/// Whether text says nothing a person could read: no letter or digit in it. A list of the characters that
/// show nothing would always miss one (there are many, and new ones are added); the other way round is
/// short: a question needs something to read. The Hangul fillers are called letters and draw nothing, so
/// they do not count.
fn is_blank(text: &str) -> bool {
    !text.chars().any(|c| c.is_alphanumeric() && !FILLERS.contains(&c))
}

fn clip(text: &str, most: usize) -> String {
    // A zero in the text would end it early in the window that shows it.
    text.chars().filter(|c| *c != '\0').take(most).collect()
}

/// The shortest app name that can show a question is about the app: a shorter one (`X`, `Go`) is a part of
/// too many other words.
const LEAST_NAME_CHARS: usize = 4;

/// Whether `question` names `name` as a word of its own, in any letter case: the name is there, and no
/// letter or digit stands against either end of it. A short name is never found: it would be found inside
/// other words, and the person must be told which app is meant.
fn names_app(question: &str, name: &str) -> bool {
    if name.chars().count() < LEAST_NAME_CHARS {
        return false;
    }
    // Looked for in the lower-case texts only, so that every position is one of those texts' own.
    let (question, name) = (question.to_lowercase(), name.to_lowercase());
    question.match_indices(name.as_str()).any(|(at, found)| {
        let before = question.get(..at).and_then(|head| head.chars().next_back());
        let after = question.get(at.saturating_add(found.len())..).and_then(|tail| tail.chars().next());
        !before.is_some_and(char::is_alphanumeric) && !after.is_some_and(char::is_alphanumeric)
    })
}

/// The names of the other apps that go down with this one, as one piece of text of bounded length.
fn names_list(names: &[String]) -> String {
    const MOST_NAMES: usize = 8;
    const MOST_LETTERS: usize = 60;
    let mut shown: Vec<String> = names.iter().take(MOST_NAMES).map(|name| clip(name, MOST_LETTERS)).collect();
    if names.len() > MOST_NAMES {
        shown.push("…".into());
    }
    shown.join(", ")
}

/// The title and the question to show: the page's words, cut to a size a window can hold; the name of
/// the app, as the shell knows it, when the page's question does not name it (the question is the
/// page's, and the person must be told whom it is about whatever the page wrote); and, when other apps
/// have a window in a process that is about to be ended, the sentence that names them. With no other
/// app that sentence is left out.
fn question_text(words: &ForceWords, name: &str, also: &[String]) -> (String, String) {
    let mut question = clip(&words.question, MOST_QUESTION);
    let name = clip(name, 60);
    let name = name.trim();
    if !name.is_empty() && !names_app(&question, name) {
        question.push_str("\n\n");
        question.push_str(name);
    }
    if !also.is_empty() {
        question.push_str("\n\n");
        // The first `{others}` only: a page that wrote it twice would otherwise double the list.
        let sentence = clip(&words.shared, MOST_SHARED).replacen("{others}", &names_list(also), 1);
        question.push_str(&clip(&sentence, MOST_SENTENCE));
    }
    (clip(&words.title, MOST_TITLE), question)
}

/// What to do once the person has said yes, from what stands behind the app's windows NOW. Only a
/// process that the person was asked about (it was in the plan) and that still stands behind one
/// of the app's windows is ended; every window whose process may not be ended, or is no longer
/// the same, or is not one that was asked about, is asked to close instead.
fn after_answer(asked: &control::Plan, now: &[(isize, Behind)]) -> (Vec<u32>, Vec<isize>) {
    let again = control::plan(now);
    let end: Vec<u32> = again.end.iter().copied().filter(|pid| asked.end.contains(pid)).collect();
    let mut close = again.close;
    // A process that was not in the question has come to stand behind a window of the app.
    for pid in again.end.iter().filter(|pid| !asked.end.contains(pid)) {
        close.extend(windows_behind(now, *pid));
    }
    (end, close)
}

/// The windows among `now` that stand in front of `pid`.
fn windows_behind(now: &[(isize, Behind)], pid: u32) -> Vec<isize> {
    now.iter().filter(|(_, behind)| *behind == Behind::Program(pid)).map(|(window, _)| *window).collect()
}

/// The answer to the question. In a development build a test can answer for the person (a program
/// that waits for a click could not be driven); the release build always asks.
fn ask(title: &str, question: &str) -> bool {
    #[cfg(debug_assertions)]
    if let Some(answer) = std::env::var("WOWOS_FORCE_QUIT").ok().as_deref().and_then(hook_answer) {
        log::debug!("force quit: the question was answered by the test hook ({})", if answer { "yes" } else { "no" });
        return answer;
    }
    confirmed(title, question)
}

/// What the development hook `WOWOS_FORCE_QUIT` says: `yes` or `no`.
#[cfg(debug_assertions)]
fn hook_answer(value: &str) -> Option<bool> {
    match value.trim().to_ascii_lowercase().as_str() {
        "yes" | "ok" => Some(true),
        "no" | "cancel" => Some(false),
        _ => None,
    }
}

/// Force Quit, on its own thread. Never ends the shell's process (File Explorer's windows belong to
/// it), the Store apps' shared frame host, a Windows process or this program: those windows are
/// asked to close. For anything else it asks first, and looks again after the answer, because the
/// windows may have changed while the question was open.
fn force_quit(shared: &Shared, id: &str, words: &ForceWords) {
    let Some(app) = running(shared, id) else { return };
    // The core cannot tell cheaply whether it may end such a program (opening it is refused), and
    // the menus do not offer it. A polite request is all that is made, and Windows may drop it too.
    if app.meta.elevated {
        log::info!("force quit refused: the app runs as administrator; its windows are asked to close");
        app.windows.iter().for_each(|w| control::close(hwnd(w.id)));
        return;
    }
    let asked = control::plan(&look_behind(&app.windows));
    if asked.end.is_empty() {
        // Nothing here may be ended, so there is nothing to ask about: the same as Quit.
        log::debug!("force quit: nothing may be ended; {} window(s) asked to close", asked.close.len());
        asked.close.iter().for_each(|w| control::close(hwnd(*w)));
        return;
    }
    // Other apps that have a window in a process about to be ended go down with it: say so.
    let others: Vec<(String, Vec<Behind>)> = {
        let apps = lock(&shared.snapshot).apps.clone();
        apps.iter()
            .filter(|other| other.meta.id != id)
            .map(|other| (other.meta.name.clone(), look_behind(&other.windows).into_iter().map(|(_, behind)| behind).collect()))
            .collect()
    };
    let also = control::sharing(&asked.end, &others);
    let (title, question) = question_text(words, &app.meta.name, &also);
    log::debug!("force quit: asking about {} process(es); {} other app(s) share them", asked.end.len(), also.len());
    if !ask(&title, &question) {
        log::debug!("force quit: the person said no");
        return;
    }
    // The windows may have changed while the question was open: a window may have closed, the app
    // may have quit, a process id may have gone to another program. Only what is found now to
    // stand behind a window of this very app, and was asked about, is ended.
    let windows = running(shared, id).map(|app| app.windows).unwrap_or_default();
    let now = look_behind(&windows);
    let (end, close) = after_answer(&asked, &now);
    let (mut ended, mut kept) = (0, 0);
    for pid in end {
        if control::terminate(pid) {
            ended += 1;
        } else {
            kept += 1;
            log::warn!("force quit: a process could not be ended; its windows are asked to close");
            windows_behind(&now, pid).into_iter().for_each(|w| control::close(hwnd(w)));
        }
    }
    close.iter().for_each(|w| control::close(hwnd(*w)));
    log::info!("force quit: {ended} process(es) ended, {kept} could not be ended");
}

#[tauri::command]
pub fn hide_app(shared: Core, id: String) {
    if let Some(app) = running(&shared, &id)
        && !dry::would("hide an app")
    {
        app.windows.iter().for_each(|w| control::minimize(hwnd(w.id)));
    }
}

/// The windows to minimise so that only the app `keep` stays: those of every other app that are not
/// minimised already. With no app to keep (nothing in front, or an app that is not running any
/// more) there is nothing to keep and so nothing to hide.
fn others_to_hide(apps: &[AppSnapshot], keep: Option<&str>) -> Vec<isize> {
    let Some(keep) = keep.filter(|keep| apps.iter().any(|app| app.meta.id == *keep)) else {
        return Vec::new();
    };
    apps.iter().filter(|app| app.meta.id != keep).flat_map(|app| app.windows.iter()).filter(|w| !w.minimized).map(|w| w.id).collect()
}

/// Hides every app but the one in front. On the desktop the bar sends no id: then nothing is hidden.
#[tauri::command]
pub fn hide_others(shared: Core, id: Option<String>) {
    let apps = lock(&shared.snapshot).apps.clone();
    let windows = others_to_hide(&apps, id.as_deref());
    if windows.is_empty() {
        log::debug!("hide_others: nothing to hide");
        return;
    }
    if dry::would("hide the other apps") {
        return;
    }
    windows.into_iter().for_each(|w| control::minimize(hwnd(w)));
}

#[tauri::command(async)]
pub fn toggle_topmost(shared: Core, id: i64) {
    note_thread("toggle_topmost");
    if let Some(window) = tracked(&shared, "toggle_topmost", Some(id))
        && !dry::would("toggle keeping a window on top")
    {
        // The answer is the state asked for: the window has not changed yet when this returns, so
        // it is never read again afterwards.
        let on = control::toggle_topmost(window);
        log::debug!("toggle_topmost: keeping on top is now {}", if on { "on" } else { "off" });
    }
}

#[tauri::command(async)]
pub fn arrange_window(shared: Core, id: i64, how: String) -> Result<(), String> {
    note_thread("arrange_window");
    let how = Arrange::parse(&how).ok_or_else(|| format!("unknown arrangement: {how}"))?;
    if let Some(window) = tracked(&shared, "arrange_window", Some(id))
        && !dry::would("arrange a window")
    {
        control::arrange(window, how);
    }
    Ok(())
}

/// Whether a chord is one a page may have typed: it must read as a chord, and be one a menu shows.
/// The library applies the same rule again inside `control::send_keys`; this one is for the answer
/// to the page, which is an error only for a chord that is wrong in itself.
fn chord_allowed(text: &str) -> bool {
    Chord::parse(text).is_some_and(|chord| control::page_may_send(&chord))
}

/// Types a key chord into a window: the one named, which must be one the tracker lists, or the
/// window in front when none is named (the menus disable their key items when nothing is in front).
#[tauri::command(async)]
pub fn send_keys(shared: Core, chord: String, window: Option<i64>) -> Result<(), String> {
    note_thread("send_keys");
    if !chord_allowed(&chord) {
        return Err("not a chord a menu shows".into());
    }
    if let Some(window) = tracked(&shared, "send_keys", window)
        && !dry::would("send keys to a window")
        && !control::send_keys(Some(window), &chord)
    {
        log::debug!("send_keys: the keys were not sent");
    }
    Ok(())
}

// Pins ------------------------------------------------------------------------------------------
//
// `pin_app` and `move_dock_app` decide the new list inside `Shared::change_pins`, from the pins as
// they are at that moment, so two of them at once cannot lose each other's change; it also builds
// the dock for the new list in the same update, so the pages never see one without the other. It
// waits for a rebuild that is in progress, which is why they are asynchronous commands, and why the
// waiting is done on the runtime's blocking pool and not on a worker: a worker that waited behind a
// slow rebuild would be one fewer for every other command, and the main thread must not wait at all.

/// Runs `work` on a thread of its own (named `wowos-blocking`), which is not one of the workers that
/// commands run on, and waits for its answer without holding a worker. The runtime's own blocking pool
/// is not used: it panics when the system has no thread to give, and a release build aborts on a panic;
/// here the refusal is an error answer, and the work is not done.
pub(crate) async fn blocking<R: Send + 'static>(work: impl FnOnce() -> R + Send + 'static) -> Result<R, String> {
    let (answer, mut hear) = tauri::async_runtime::channel(1);
    thread::Builder::new()
        .name("wowos-blocking".into())
        .spawn(move || {
            // The room for the answer is made, so this never waits; if nobody listens any more it is dropped.
            let _ = answer.try_send(work());
        })
        .map_err(|error| error.to_string())?;
    hear.recv().await.ok_or_else(|| "the work ended without an answer".to_owned())
}

/// What pinning or moving an app does to the pins: the new list, or `None` when nothing changes, or
/// why it is refused (an id that is empty, one of the dock's own, the file manager, or an app that
/// is neither pinned, running nor listed; a list that would grow past the limit).
fn pins_after_move(pins: &[String], id: &str, before: Option<&str>, running: bool, listed: bool) -> Result<Option<Vec<String>>, String> {
    dock_model::check_movable(id, pins.iter().any(|pin| pin == id), running, listed)?;
    dock_model::reorder(pins, id, before)
}

/// The pins with `id` taken out, or `None` when it was not pinned. Not checked in any way, so that a
/// pin that is wrong can always be taken away.
fn pins_after_unpin(pins: &[String], id: &str) -> Option<Vec<String>> {
    pins.iter().any(|pin| pin == id).then(|| pins.iter().filter(|pin| *pin != id).cloned().collect())
}

/// Pins an app, last in the dock, or unpins it. Only an app the dock knows can be pinned.
#[tauri::command]
pub async fn pin_app(shared: Core<'_>, id: String, pinned: bool) -> Result<(), String> {
    let shared: Arc<Shared> = shared.inner().clone();
    blocking(move || {
        note_thread("pin_app");
        // Nothing changes: nothing is written.
        shared
            .change_pins(|pins| {
                if pinned {
                    pins_after_move(pins, &id, None, is_running(&shared, &id), shared.is_listed(&id))
                } else {
                    Ok(pins_after_unpin(pins, &id))
                }
            })
            .map(drop)
    })
    .await?
}

/// Dragging an icon in the dock: puts app `id` in front of app `before`, or last when `before` is
/// null, and pins it if it was not pinned. Unpinning is `pin_app` with `pinned: false`. The
/// arithmetic and the refusals are `dock_model::reorder` and `check_movable`.
#[tauri::command]
pub async fn move_dock_app(shared: Core<'_>, id: String, before: Option<String>) -> Result<(), String> {
    let shared: Arc<Shared> = shared.inner().clone();
    blocking(move || {
        note_thread("move_dock_app");
        // A drop where the app already was changes nothing, so nothing is written.
        shared
            .change_pins(|pins| pins_after_move(pins, &id, before.as_deref(), is_running(&shared, &id), shared.is_listed(&id)))
            .map(drop)
    })
    .await?
}

/// Has the person choose a folder, in Windows' own window, and keeps it in the dock behind those that are there.
#[tauri::command]
pub async fn add_dock_folder(shared: Core<'_>) -> Result<(), String> {
    let shared: Arc<Shared> = shared.inner().clone();
    blocking(move || {
        note_thread("add_dock_folder");
        // Windows' own window, or what a development build answers in the person's place; a dry run shows none.
        keep_folders(&shared, settings_file::ask(Ask::Folder).folder().into_iter().collect(), None);
    })
    .await
}

/// The folders of these that the dock can keep: those that Windows can be asked to open by their path, but not Downloads, which has a place
/// of its own there.
pub(crate) fn worth_keeping(mut folders: Vec<KeptFolder>) -> Vec<KeptFolder> {
    let downloads = wowos_shell::newest::downloads().map(|path| folders::id_of(&path.to_string_lossy()));
    folders.retain(|folder| finder::check_path(&folder.path).is_ok() && Some(folders::id_of(&folder.path)) != downloads);
    folders
}

/// Keeps these folders in the dock, in front of the kept folder `before` or behind them all. Not on the main thread.
pub(crate) fn keep_folders(shared: &Shared, new: Vec<KeptFolder>, before: Option<&str>) {
    let new = worth_keeping(new);
    shared.change_folders(|kept| folders::with(kept, &new, before));
}

/// Puts a folder that is kept in the dock in front of the kept folder `before`, or behind them all when that is null.
#[tauri::command]
pub async fn move_dock_folder(shared: Core<'_>, id: String, before: Option<String>) -> Result<(), String> {
    let shared: Arc<Shared> = shared.inner().clone();
    blocking(move || {
        note_thread("move_dock_folder");
        shared.change_folders(|kept| Some(folders::moved(kept, &id, before.as_deref())));
    })
    .await
}

/// Takes a folder out of the dock. The folder itself stays as it is.
#[tauri::command]
pub async fn remove_dock_folder(shared: Core<'_>, id: String) -> Result<(), String> {
    let shared: Arc<Shared> = shared.inner().clone();
    blocking(move || {
        note_thread("remove_dock_folder");
        shared.change_folders(|kept| Some(kept.iter().filter(|folder| folders::id_of(&folder.path) != id).cloned().collect()));
    })
    .await
}

/// What a plain command answers when the opener had no place for its job: the same thing is being opened
/// already (a second click on the same item), which is no wrong; or too many other things are.
const TOO_MANY_OPENS: &str = "too many things are being opened";

fn after_refusal(refused: Refused) -> Result<(), String> {
    match refused {
        Refused::Same => Ok(()),
        Refused::Full => Err(TOO_MANY_OPENS.to_owned()),
    }
}

/// What a plain command's job that ended badly leaves in the log: what it was and the error number,
/// never the target.
fn note_outcome(what: &str, outcome: opener::Outcome) {
    match outcome {
        opener::Outcome::Done | opener::Outcome::Revealed => {}
        opener::Outcome::Declined => log::debug!("{what}: declined when Windows asked about it"),
        opener::Outcome::Gone => log::debug!("{what}: the item is not there any more"),
        opener::Outcome::Failed(code) => log::warn!("{what}: Windows could not open it (error {code})"),
    }
}

/// The name the dock shows for one of its own items or for a folder that is kept there.
fn item_name(shared: &Shared, id: &str) -> Option<String> {
    match id {
        ID_FILES => Some(shared.labels.files.clone()),
        ID_DOWNLOADS => Some(shared.labels.downloads.clone()),
        ID_BIN => Some(shared.labels.bin.clone()),
        _ => shared.folder(id).map(|folder| folder.name),
    }
}

/// The target of one of the dock's own items.
pub(crate) fn item_target(id: &str) -> Option<&'static str> {
    match id {
        ID_FILES => Some("explorer.exe"),
        ID_DOWNLOADS => Some("shell:Downloads"),
        ID_BIN => Some("shell:RecycleBinFolder"),
        _ => None,
    }
}

/// What opens a folder that is kept in the dock, with its key among the opener's jobs. It is looked at first: there could be a program in its
/// place by now, which a click on a folder is not to start.
fn folder_job(folder: &KeptFolder) -> Option<(String, opener::Job)> {
    finder::plan(&files::hit_at(&folder.path, true), false, false).ok().map(|plan| (plan.key, plan.job))
}

/// The display that the asking page is on, by its id. What it asks for opens there too.
fn display_of(shared: &Shared, window: &WebviewWindow) -> Option<String> {
    shared.screen_of(window.hwnd().ok()?).map(|screen| screen.display.id)
}

/// Opens one of the dock's items (the file manager, a folder that is kept there, Downloads, the Recycle Bin) or the App Grid.
#[tauri::command]
pub fn open_item(window: WebviewWindow, shared: Core, id: String) -> Result<(), String> {
    shared.panels.close(&shared, None, None);
    if id == "grid" {
        return shared.overlays.toggle(&shared, "grid", display_of(&shared, &window));
    }
    open_own_item(&shared, id)
}

/// The call into Windows is made on the opener's thread and not waited for: this answers at once. When it fails
/// the dock is told (`dock://start-failed`), because Windows shows nothing of its own.
fn open_own_item(shared: &Arc<Shared>, id: String) -> Result<(), String> {
    let job = match shared.folder(&id) {
        Some(folder) => folder_job(&folder),
        None => item_target(&id).map(|target| (target.to_owned(), opener::Job::open(target))),
    };
    let (Some((key, job)), Some(name)) = (job, item_name(shared, &id)) else {
        return Err(format!("unknown item: {id}"));
    };
    let told = shared.clone();
    opener::hand(&key, job, "open an item", move |outcome| {
        note_outcome("open_item", outcome);
        if matches!(outcome, opener::Outcome::Gone | opener::Outcome::Failed(_)) {
            tell_start_failed(&told, &id, &name, false);
        }
    })
    .or_else(after_refusal)
}

/// A click has just chosen something in a window that goes away for it. If another click follows at the same place, as the second one
/// of a double click does, it is kept from what is behind that window.
#[tauri::command]
pub fn keep_second_click() {
    // Here and not on a thread of its own: this is where the program's messages are handled, and where it is in place before
    // anything that the page asks for next.
    wowos_shell::second_click::keep();
}

/// Shows the newest files of a folder in the dock, Downloads or one that is kept there, in a panel at its icon, and answers with the panel's
/// token as `open_panel` does. Where it cannot be said soon what is in the folder, the folder is opened, and the answer is none.
#[tauri::command]
pub async fn open_newest(window: WebviewWindow, shared: Core<'_>, id: String, anchor: Anchor) -> Result<Option<u32>, String> {
    let shared: Arc<Shared> = shared.inner().clone();
    let from = window.hwnd().map_err(|error| error.to_string())?;
    let (from, label) = (hwnd_id(from), window.label().to_owned());
    let work = move || {
        note_thread("open_newest");
        let folder = shared.folder(&id);
        let Some(name) = item_name(&shared, &id).filter(|_| folder.is_some() || id == ID_DOWNLOADS) else {
            return Err(format!("unknown folder: {id}"));
        };
        let Some(newest) = newest::read(&id, folder.map(|folder| folder.path)) else {
            return open_own_item(&shared, id).map(|()| None);
        };
        // On the main thread, where every panel is opened.
        let (tell, hear) = mpsc::channel();
        previews::on_main(&shared, move |core| {
            let request = core.newest.keep(&id, &name, newest);
            core.previews.close(core);
            let _ = tell.send(core.panels.open(core, &label, hwnd(from), request, anchor));
        });
        hear.recv().map(Some).map_err(|error| error.to_string())
    };
    blocking(work).await?
}

/// Opens a file of that panel, or shows it in its folder: by the same rules as one that Search found (`open_file`). The panel goes. When it
/// fails the dock says so, with the name of the file.
#[tauri::command]
pub async fn open_newest_file(shared: Core<'_>, set: f64, row: f64, reveal: Option<bool>) -> Result<(), &'static str> {
    let shared: Arc<Shared> = shared.inner().clone();
    let (Some(set), Some(row)) = (finder::whole(set), finder::whole(row)) else { return Err("stale") };
    let (hit, at) = (shared.newest.pick(set, row).ok_or("stale")?, shared.newest.at());
    shared.panels.close(&shared, None, None);
    open_shown("open_newest_file", shared, at, hit, reveal.unwrap_or(false)).await
}

/// Opens a file that a page was shown by its name, or shows it in its folder, by the same rules as one that Search found (`open_file`). The
/// page that asked has gone by then, so the dock says what went wrong, at its item `at`.
async fn open_shown(command: &'static str, shared: Arc<Shared>, at: String, hit: FileHit, reveal: bool) -> Result<(), &'static str> {
    let name = hit.name.clone();
    let failed = move || tell_start_failed(&shared, &at, &name, false);
    let work = move || {
        note_thread(command);
        let runs_now = files::path_runs(&hit.path);
        let plan = match finder::plan(&hit, reveal, runs_now) {
            Ok(plan) => plan,
            Err(problem) => {
                log::debug!("{command}: the path was refused ({problem:?})");
                failed();
                return;
            }
        };
        log::debug!("{command}: {:?}", plan.action);
        let failed = Arc::new(failed);
        let told = failed.clone();
        let handed = opener::hand(&plan.key, plan.job, &plan.what, move |outcome| {
            note_outcome(command, outcome);
            if matches!(outcome, opener::Outcome::Gone | opener::Outcome::Failed(_)) {
                told();
            }
        });
        if handed.is_err_and(|refused| after_refusal(refused).is_err()) {
            failed();
        }
    };
    blocking(work).await.map_err(|_| "failed")
}

// Status ----------------------------------------------------------------------------------------

#[tauri::command]
pub fn set_volume(shared: Core, level: f32) {
    if !dry::would("set the volume") {
        status(&shared, Command::SetVolume(level));
    }
}

#[tauri::command]
pub fn toggle_mute(shared: Core) {
    if !dry::would("toggle mute") {
        status(&shared, Command::ToggleMute);
    }
}

#[tauri::command]
pub fn set_brightness(shared: Core, level: f32) {
    if !dry::would("set the brightness") {
        status(&shared, Command::SetBrightness(level));
    }
}

#[tauri::command]
pub fn media_control(shared: Core, action: String) -> Result<(), String> {
    let action = MediaAction::parse(&action).ok_or_else(|| format!("unknown media action: {action}"))?;
    if !dry::would("control the media") {
        status(&shared, Command::Media(action));
    }
    Ok(())
}

/// Switches Wi-Fi or Bluetooth on or off. Windows may ask the person whether apps may do that, and the radio takes a second or
/// two, so it is done on a thread of its own and the answer comes when it is over. Rejects `not-allowed` (the person, or whoever
/// looks after the computer, does not let apps switch radios), `busy` (this radio is being switched already) and `failed`.
#[tauri::command]
pub async fn set_radio(shared: Core<'_>, radio: String, on: bool) -> Result<(), &'static str> {
    /// For each of the two, whether it is being switched.
    static UNDER_WAY: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];
    let Some(radio) = Radio::parse(&radio) else { return Err("failed") };
    if dry::would("switch a radio") {
        return Ok(());
    }
    let shared: Arc<Shared> = shared.inner().clone();
    let work = move || {
        note_thread("set_radio");
        let under_way = &UNDER_WAY[radio as usize];
        if under_way.swap(true, Ordering::SeqCst) {
            return Err("busy");
        }
        let _com = ComGuard::multithreaded();
        let outcome = radios::switch(radio, on);
        under_way.store(false, Ordering::SeqCst);
        // However it went, what the pages show is read again.
        status(&shared, Command::Refresh);
        outcome.map_err(|refusal| {
            log::info!("set_radio: Windows did not switch it ({refusal:?})");
            match refusal {
                Refusal::NotAllowed => "not-allowed",
                Refusal::Failed => "failed",
            }
        })
    };
    blocking(work).await.unwrap_or(Err("failed"))
}

/// Keeps the display on and the computer from going to sleep by itself, until told to stop or the program ends.
#[tauri::command]
pub fn keep_awake(shared: Core, on: bool) {
    if !dry::would("keep the computer awake, or stop doing so") {
        status(&shared, Command::KeepAwake(on));
    }
}

/// The hub shows the outputs and the apps that have sound, or has stopped showing them. They are read only in between. It also
/// ends with the hub itself, whatever the hub's page does, and never begins without it.
#[tauri::command]
pub fn watch_sound(shared: Core, on: bool) {
    shared.panels.while_open(panels::HUB, || status(&shared, Command::WatchSound(on)));
}

/// The hub shows the load of the processor and the memory, or has stopped showing it. Read once a second and only in between, and it ends
/// with the hub itself, as the sound's does, whatever the hub's page does.
#[tauri::command]
pub fn watch_load(shared: Core, on: bool) {
    shared.panels.while_open(panels::HUB, || status(&shared, Command::WatchLoad(on)));
}

/// Lets sound come out of another output. What became of it shows in the status.
#[tauri::command]
pub fn choose_output(shared: Core, id: String) {
    if !dry::would("choose where sound comes out") {
        status(&shared, Command::ChooseOutput(id));
    }
}

#[tauri::command]
pub fn set_app_volume(shared: Core, id: String, level: f32) {
    if !dry::would("set the volume of an app") {
        status(&shared, Command::SetAppVolume(id, level));
    }
}

#[tauri::command]
pub fn mute_app(shared: Core, id: String, muted: bool) {
    if !dry::would("mute an app, or let it be heard again") {
        status(&shared, Command::MuteApp(id, muted));
    }
}

// The Wallpaper page -----------------------------------------------------------------------------

/// What only the window of Settings may ask for: the Wallpaper page is the only one that draws, saves or puts back a picture, and no other page
/// has a reason to.
fn settings_only(window: &WebviewWindow) -> Result<(), String> {
    if window.label() == crate::wallpapers::WINDOW { Ok(()) } else { Err("settings only".to_owned()) }
}

/// What the Wallpaper page shows besides the settings. The same is sent whole with `wallpaper://changed`.
#[tauri::command]
pub fn wallpaper_info(window: WebviewWindow, shared: Core) -> Result<WallpaperInfo, String> {
    settings_only(&window)?;
    shared.wallpapers.info(&shared)
}

/// Puts back the wallpaper that was there before WowOS's own, also when the setting says that WowOS leaves it alone already.
#[tauri::command]
pub fn restore_wallpaper(window: WebviewWindow, shared: Core) -> Result<(), String> {
    settings_only(&window)?;
    shared.wallpapers.restore(&shared)
}

/// Saves a copy of the picture at a size into Pictures; none stops the one that is being saved. Answers at once, and the progress comes
/// with `wallpaper://changed`.
#[tauri::command]
pub fn save_wallpaper(window: WebviewWindow, shared: Core, size: Option<SaveSize>) -> Result<(), String> {
    settings_only(&window)?;
    shared.wallpapers.save(&shared, size)
}

/// Shows the copy that was saved last in its folder.
#[tauri::command]
pub fn show_saved_wallpaper(window: WebviewWindow, shared: Core) -> Result<(), String> {
    settings_only(&window)?;
    shared.wallpapers.show_saved(&shared)
}

// The taskbar's trial ------------------------------------------------------------------------------

/// What the page is told when the trial cannot be started yet, or has run out before Keep: codes that it words (`lib/setting-error.ts`).
const TRIAL_STARTING: &str = "taskbar-trial:starting";
const TRIAL_OVER: &str = "taskbar-trial:over";

/// Whether the settings keep the taskbar away in this start: by the switch of a plain start, or with `--beside` by the one that was kept.
fn goes_by_settings(mode: Mode, general: &GeneralSettings) -> bool {
    match mode {
        Mode::Safe => false,
        Mode::Full => general.hide_taskbar,
        Mode::Beside => general.in_place,
    }
}

/// Why the taskbar cannot be tried now, or None when it can. A trial is for a start with `--beside`: a plain one hides the taskbar by its own switch
/// and has no question, safe mode leaves it alone, and a taskbar that is kept away has nothing to try.
fn no_trial_because(mode: Mode, general: &GeneralSettings) -> Option<&'static str> {
    match mode {
        Mode::Safe => Some("the taskbar is left alone in safe mode"),
        Mode::Full => Some("a plain start hides the taskbar by its own switch, without a trial"),
        Mode::Beside if general.in_place => Some("the taskbar is hidden already"),
        Mode::Beside => None,
    }
}

/// What a page is answered to the start of a trial, from what the desk said. A trial that is asked for or runs already is not a refusal: the
/// person wants one, and one is there (a second click while the first is being made).
fn start_answer(asked: Result<(), TrialRefusal>) -> Result<(), String> {
    match asked {
        Ok(()) | Err(TrialRefusal::Busy) => Ok(()),
        Err(TrialRefusal::NotRunning) => Err(TRIAL_STARTING.to_owned()),
    }
}

/// The person switched "Hide the Windows taskbar" on in a start with `--beside`: the taskbar goes for 20 seconds, and comes back by itself unless the
/// person keeps it so (`keep_taskbar_trial`). Answers at once, before anything is hidden: the desk thread does that, and the pages are told what
/// came of it (the taskbar hidden with the seconds that are left, or the reason it was left alone) with `info://changed`.
#[tauri::command]
pub fn start_taskbar_trial(window: WebviewWindow, shared: Core) -> Result<(), String> {
    settings_only(&window)?;
    if let Some(why) = no_trial_because(shared.options.mode, &shared.settings().general) {
        return Err(why.to_owned());
    }
    if dry::would("hide the taskbar for a trial") {
        return Ok(());
    }
    start_answer(shared.desk.ask_trial())
}

/// What a page is answered to Keep. A second one (a double click) finds no trial and the taskbar kept already, which is what the person wants.
fn keep_answer(kept: bool, in_place: bool) -> Result<(), String> {
    if kept || in_place { Ok(()) } else { Err(TRIAL_OVER.to_owned()) }
}

/// Keep: the taskbar stays away from this start on (`general.inPlace`). Only while the trial runs with time left, by the core's clock, and not
/// by the page's.
#[tauri::command]
pub fn keep_taskbar_trial(window: WebviewWindow, shared: Core) -> Result<(), String> {
    settings_only(&window)?;
    let kept = shared.desk.keep_trial(Instant::now(), || make_change(&shared, |settings| settings.general.in_place = true));
    keep_answer(kept, shared.settings().general.in_place)
}

/// Put It Back: the taskbar comes back now. With no trial this is nothing.
#[tauri::command]
pub fn end_taskbar_trial(window: WebviewWindow, shared: Core) -> Result<(), String> {
    settings_only(&window)?;
    shared.desk.end_trial();
    Ok(())
}

// Actions ---------------------------------------------------------------------------------------

/// Runs `work` on a thread of its own, named. When the system has no thread to give the work is not done
/// and the command answers with an error: a session action that cannot be carried out says so.
fn on_thread(name: &str, work: impl FnOnce() + Send + 'static) -> Result<(), String> {
    thread::Builder::new().name(name.to_owned()).spawn(work).map(drop).map_err(|error| {
        log::warn!("could not start the thread {name}: {error}");
        "could not start the work".to_owned()
    })
}

/// The dry run's answer for an action of the session: the line, and whether to do nothing. The id is one
/// of the fixed words of `act`.
fn dry_action(id: &str) -> bool {
    dry::would(&format!("run the action {id}"))
}

/// Hands an action's target to the opener: the call into Windows is made on its thread, and this answers
/// at once. `id` is the action's fixed word, for the dry run's line.
fn open_for_action(id: &'static str, target: &str) -> Result<(), String> {
    let what = format!("run the action {id}");
    opener::hand(target, opener::Job::open(target), &what, move |outcome| note_outcome(id, outcome)).or_else(after_refusal)
}

/// What an action that opens Settings at a place begins with: the page id or the name of the setting follows.
const SETTINGS_WAY: &str = "settings:";

#[tauri::command]
pub fn run_action(window: WebviewWindow, shared: Core, id: String) -> Result<(), String> {
    act(&shared, &id, || display_of(&shared, &window))
}

/// Does one of the actions that have a name: for a page, for a key that works in every program and for a corner of a
/// display. `on` says which display to do it on. On the main thread.
pub(crate) fn act(shared: &Arc<Shared>, id: &str, on: impl FnOnce() -> Option<String>) -> Result<(), String> {
    let shared = shared.clone();
    match id {
        "toggle-theme" => {
            if dry_action("toggle-theme") {
                return Ok(());
            }
            let next = if shared.state().appearance.theme == Scheme::Dark { Scheme::Light } else { Scheme::Dark };
            on_thread("wowos-theme", move || {
                shared.wallpapers.switched(next == Scheme::Dark);
                appearance::set_theme(next);
                // The look thread reads the theme afresh and tells the pages.
                shared.nudge.poke();
            })?;
        }
        // The logo menu's way to the Windows taskbar and away from it again. Shown, it is there for now and no setting changes; hidden, it goes for good,
        // also where it was switched off in Settings. The desk does it, and the pages hear what came of it (`info://changed`).
        "show-taskbar" => {
            if goes_by_settings(shared.options.mode, &shared.settings().general) {
                shared.desk.show_for_now();
            } else {
                shared.desk.end_trial();
            }
        }
        "hide-taskbar" => {
            if shared.options.mode == Mode::Full {
                make_change(&shared, |settings| settings.general.hide_taskbar = true);
            } else if !goes_by_settings(shared.options.mode, &shared.settings().general) {
                return Err("beside the taskbar it is hidden in Settings, by a trial (start_taskbar_trial)".to_owned());
            }
            shared.desk.follow_settings();
        }
        "show-desktop" => {
            if !dry_action("show-desktop") {
                control::toggle_desktop();
            }
        }
        "windows-settings" => return open_for_action("windows-settings", &actions::settings_address("")),
        "network-settings" => return open_for_action("network-settings", &actions::settings_address("network")),
        "battery-settings" => return open_for_action("battery-settings", &actions::settings_address("powersleep")),
        "wifi-settings" => return open_for_action("wifi-settings", &actions::settings_address("network-wifi")),
        "bluetooth-settings" => return open_for_action("bluetooth-settings", &actions::settings_address("bluetooth")),
        "sound-settings" => return open_for_action("sound-settings", &actions::settings_address("sound")),
        // Where a person lets apps switch radios, or does not.
        "radio-settings" => return open_for_action("radio-settings", &actions::settings_address("privacy-radios")),
        "task-manager" => return open_for_action("task-manager", actions::TASK_MANAGER),
        "lock" => {
            if !dry_action("lock") {
                let _ = actions::lock();
            }
        }
        // Sleeping returns only on waking, so it must not hold up the interface.
        "sleep" => {
            if !dry_action("sleep") {
                on_thread("wowos-sleep", || {
                    let _ = actions::sleep();
                })?;
            }
        }
        "restart" => {
            if !dry_action("restart") {
                on_thread("wowos-restart", || {
                    if confirmed("Restart", "Restart this computer now?\n\nApps will be asked to close, and can ask you to save your work.") {
                        actions::restart();
                    }
                })?;
            }
        }
        "shut-down" => {
            if !dry_action("shut-down") {
                on_thread("wowos-shut-down", || {
                    if confirmed("Shut Down", "Shut down this computer now?\n\nApps will be asked to close, and can ask you to save your work.") {
                        actions::shut_down();
                    }
                })?;
            }
        }
        "sign-out" => {
            if !dry_action("sign-out") {
                on_thread("wowos-sign-out", || {
                    if confirmed("Sign Out", "Sign out now?\n\nApps will be asked to close, and can ask you to save your work.") {
                        actions::sign_out();
                    }
                })?;
            }
        }
        // Windows shows its own confirmation for this one.
        "empty-bin" => {
            if !dry_action("empty-bin") {
                on_thread("wowos-empty-bin", move || {
                    actions::empty_bin(None);
                    // Only now has the answer about the bin changed, so only now is it asked for out
                    // of turn: asked for earlier it would find the bin as it was and wait out a pause.
                    shared.bin_recheck.store(true, Ordering::SeqCst);
                    shared.nudge.poke();
                })?;
            }
        }
        "quit" => {
            // The clock on the ending starts now. This runs on the main thread, and if that is
            // the thread that is stuck, the request below is never served; the watchdog then
            // ends the process by itself when the clock runs out.
            crate::watchdog::ending();
            shared.app.exit(0)
        }
        "open-logs" => return open_for_action("open-logs", &settings::local_dir().join("logs").to_string_lossy()),
        "open-grid" => return shared.overlays.toggle(&shared, "grid", on()),
        "open-overview" => return shared.overview.toggle(&shared, None, on()),
        // With the desktop in front there is no app, and all windows are shown.
        "open-app-overview" => {
            let front = lock(&shared.snapshot).front.app_id.clone();
            let only = front.and_then(|id| shared.dock_app(&id)).map(Owner::from);
            return shared.overview.toggle(&shared, only, on());
        }
        "open-search" => return shared.overlays.toggle(&shared, "search", on()),
        "open-settings" => crate::overlays::open_settings(&shared, "general", on().as_deref()),
        "about" | "shortcuts" => crate::overlays::open_settings(&shared, id, on().as_deref()),
        // Another One. Writes a setting only, and does nothing unless WowOS draws the wallpaper.
        "next-wallpaper" => return shared.wallpapers.next(&shared),
        // `settings:` and a page id or the name of a setting opens Settings there; a word that is neither opens General.
        word if word.starts_with(SETTINGS_WAY) => crate::overlays::open_settings(&shared, &word[SETTINGS_WAY.len()..], on().as_deref()),
        // Search's way to the bar's two panels, which the keyboard cannot reach otherwise. Nothing
        // else is done here: the bar page opens the panel as if its button had been pressed (and
        // not `open_panel`, whose anchor is the window that asks, which is Search).
        "open-hub" | "open-today" => {
            let panel = if id == "open-hub" { "hub" } else { "today" };
            let _ = shared.app.emit_to(shared.bar_on(on().as_deref()), "bar://open-panel", panel);
        }
        // Search's way to the tools of Windows that are in no list of apps.
        _ => match actions::tool(id) {
            Some((word, file)) => return open_for_action(word, &file),
            None => return Err(format!("unknown action: {id}")),
        },
    }
    Ok(())
}

// Whole-screen surfaces -------------------------------------------------------------------------

/// Opens Search, the App Grid, the view of all windows or Settings. Asking for an open one dismisses it. No page uses this
/// (they open a surface through `run_action` or `open_item`), so it exists only
/// in development builds, for tests.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn open_surface(window: WebviewWindow, shared: Core, name: String) -> Result<(), String> {
    shared.overlays.toggle(&shared, &name, display_of(&shared, &window))
}

#[tauri::command]
pub fn close_surface(window: WebviewWindow, shared: Core, name: String) {
    if name == "settings" {
        let _ = window.app_handle().get_webview_window("settings").map(|w| w.close());
    } else {
        // Search is being dismissed: what it found is not kept for a Search that comes later.
        if name == "search" {
            shared.finder.drop_set();
        }
        shared.overlays.leave(&shared, &name, Leave::Back);
    }
}

/// A surface's page has loaded and is listening. The window says which surface it is.
#[tauri::command]
pub fn surface_loaded(window: WebviewWindow, shared: Core) {
    match window.label() {
        // The takeover waits for these two. They are not overlays: handing them to the overlays
        // would only leave junk entries there.
        label @ ("bar" | "dock") => crate::watchdog::page_in(label),
        // The panel page reports too, once both its listeners are in place. Nothing waits for it, but
        // a panel asked for before it reported is held back and sent now, and a page that was reloaded
        // reports again and is sent the one it missed.
        "panel" => shared.panels.loaded(&shared),
        previews::LABEL => shared.previews.loaded(),
        switcher::LABEL => shared.switcher.loaded(),
        quick::LABEL => shared.quick.loaded(&shared),
        label => match seat_of(label) {
            // The bar of a further display: the look shows it.
            Some(seat) => {
                shared.bars.loaded(seat);
                shared.nudge.poke();
            }
            None => shared.overlays.loaded(&shared, label),
        },
    }
}

/// A surface's page has drawn what it was asked to show.
#[tauri::command]
pub fn surface_ready(window: WebviewWindow, shared: Core) {
    shared.overlays.ready(&shared, window.label());
    // Search has drawn and is about to be used: the engine is asked to get ready, if finding files is on,
    // through the finder's own thread (this is the main thread, which never touches the engine).
    if window.label() == "search" && shared.files_on() {
        shared.finder.warm();
    }
}

/// The installed apps, by name, as last read. `apps://changed` says when to ask again.
#[tauri::command]
pub fn list_apps(shared: Core) -> Vec<AppEntry> {
    shared.apps().iter().map(AppEntry::from).collect()
}

/// About this copy of the program, for Settings.
#[derive(serde::Serialize)]
pub struct Info {
    pub version: &'static str,
    /// Touching nothing outside our own windows.
    pub safe: bool,
    /// `safe`, `beside` (the Windows taskbar stays, unless the person keeps it away) or `full` (in its place).
    pub mode: &'static str,
    /// What became of the taskbar and the keys.
    #[serde(flatten)]
    pub desk: crate::desk::Report,
    /// Whether the last attempt to write the settings file failed, so that Settings can say that
    /// what it shows may not be there next time. Named `saveFailed` by `SaveStatus`.
    #[serde(flatten)]
    pub save: SaveStatus,
    /// What `undo_settings` would put back, or null. `info://changed` says when to ask again.
    pub undo: Option<UndoInfo>,
    /// The seconds that are left of the trial of the taskbar's absence, at the moment of the asking, or null when none runs. The page counts
    /// down by itself from there and is told again (`info://changed`) when the trial begins and ends.
    #[serde(rename = "trialLeft")]
    pub trial_left: Option<u32>,
}

/// What can be taken back, for the page that offers to.
#[derive(serde::Serialize)]
pub struct UndoInfo {
    pub what: journal::What,
    /// The names of the settings that it may put back, which is the page's to word.
    pub names: Vec<String>,
}

#[tauri::command]
pub fn get_info(shared: Core) -> Info {
    let mode = shared.options.mode;
    Info {
        version: env!("CARGO_PKG_VERSION"),
        safe: mode == Mode::Safe,
        mode: mode.name(),
        desk: shared.desk.report(),
        save: SaveStatus { save_failed: shared.saver.failed() },
        undo: shared.undo().map(|journal| UndoInfo { what: journal.what, names: journal.names() }),
        trial_left: shared.desk.trial_left(Instant::now()),
    }
}

/// Whether an address is one the interface may open: a Windows settings page or a web page.
fn may_open(uri: &str) -> bool {
    let lower = uri.to_ascii_lowercase();
    (lower.starts_with("ms-settings:") || lower.starts_with("https://") || lower.starts_with("http://"))
        && !uri.chars().any(|c| c.is_control() || c == '"')
}

/// Opens a Windows settings page or a web address. Nothing else: the interface cannot use this
/// to start programs or open files. The call into Windows is made on the opener's thread: this answers
/// at once, and a failure that comes later is only logged (with its error number, not the address).
#[tauri::command]
pub fn open_uri(shared: Core, uri: String) -> Result<(), String> {
    if !may_open(&uri) {
        return Err("only settings pages and web addresses can be opened".into());
    }
    shared.overlays.leave_all(&shared);
    opener::hand(&uri, opener::Job::open(&uri), "open an address", |outcome| note_outcome("open_uri", outcome)).or_else(after_refusal)
}

// Files in Search -----------------------------------------------------------------------------------

/// Looks for files and folders by name for Search. A plain command: it leaves the request for the
/// finder's thread (a newer request replaces one that has not been taken yet) and returns at once; the
/// answer comes by the event `search://files`, which carries the request's number and text back. With
/// finding files off the answer says so. See `finder.rs`.
#[tauri::command]
pub fn find_files(shared: Core, ask: f64, query: String) {
    shared.finder.ask(ask, &query);
}

/// How long `open_file` waits for the opener's thread to say how it went; after that the open goes on by
/// itself and the page is told `started`.
const OPEN_WAIT: Duration = Duration::from_secs(3);

/// Opens, or shows in its folder, a file or folder that Search found. The page names it by (set, row) in the
/// list the program kept; it never sends a path. What is done is decided here (`finder::decide`): a folder
/// is opened, anything that runs is only shown in its folder, anything else is opened with what Windows
/// has registered for it. Rejects `stale` (not the kept set, or not a row of it), `off`, `gone` (the item
/// is not there any more), `failed`.
///
/// The decision, the look at the item and the call into Windows are all made on a thread that is not a
/// worker of the runtime (`blocking`) and the opener's own, and nothing waits for Windows for more than
/// three seconds.
#[tauri::command]
pub async fn open_file(shared: Core<'_>, set: f64, row: f64, reveal: Option<bool>) -> Result<finder::Did, &'static str> {
    let shared: Arc<Shared> = shared.inner().clone();
    let (Some(set), Some(row)) = (finder::whole(set), finder::whole(row)) else { return Err("stale") };
    if !shared.files_on() {
        shared.finder.drop_set();
        return Err("off");
    }
    let Some(hit) = shared.finder.pick(set, row) else { return Err("stale") };
    let reveal = reveal.unwrap_or(false);
    blocking(move || open_hit(&shared, &hit, reveal)).await.unwrap_or(Err("failed"))
}

/// The work of `open_file`, on a thread of its own.
fn open_hit(shared: &Arc<Shared>, hit: &FileHit, reveal: bool) -> Result<finder::Did, &'static str> {
    note_thread("open_file");
    let runs_now = files::path_runs(&hit.path);
    let plan = finder::plan(hit, reveal, runs_now).map_err(|problem| {
        log::debug!("open_file: the path was refused ({problem:?})");
        "failed"
    })?;
    log::debug!("open_file: {:?}", plan.action);
    let (tell, hear) = mpsc::channel();
    let answer = match opener::hand(&plan.key, plan.job, &plan.what, move |outcome| {
        let _ = tell.send(outcome);
    }) {
        Err(refused) => finder::answer_for_refusal(refused),
        Ok(()) => match hear.recv_timeout(OPEN_WAIT) {
            Ok(outcome) => finder::answer_for(Some(outcome)),
            Err(mpsc::RecvTimeoutError::Timeout) => finder::answer_for(None),
            Err(mpsc::RecvTimeoutError::Disconnected) => Err("failed"),
        },
    };
    if answer.is_ok() {
        // Opened, shown or on its way: Search has done its work and is put away, with what it found.
        shared.finder.drop_set();
        shared.overlays.leave_all(shared);
    }
    answer
}

// Diagnostics -----------------------------------------------------------------------------------

/// One surface's window, as the system sees it.
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SurfaceReport {
    pub label: String,
    pub rect: wowos_shell::PxRect,
    pub visible: bool,
    pub adopted: bool,
    pub click_through: bool,
    pub foreground: bool,
    pub style: u32,
    pub ex_style: u32,
}

/// Where each surface's window is and how it is styled. Reveals nothing but our own windows.
/// Development builds only: no page uses it.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn debug_surfaces(shared: Core) -> Vec<SurfaceReport> {
    crate::surfaces(&shared)
}

/// What `--report` prints, and a few facts that only a test wants, for a test that drives the
/// pages and asks. Development builds only.
#[cfg(debug_assertions)]
#[derive(serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DebugReport {
    /// The lines `--report` prints, in the same words, in the same order.
    pub lines: Vec<String>,
    /// Apps that were asked to start and have no window yet.
    pub launching: usize,
    /// A Force Quit question is open.
    pub force_asking: bool,
    /// Whether the last write of the settings file failed.
    pub save_failed: bool,
    /// How many times the settings file has been written, and whether a change waits for its turn.
    pub saves_written: u64,
    pub save_pending: bool,
    /// Patches of the state handed to the publisher, and messages it has sent to the pages.
    pub patches_queued: u64,
    pub patches_emitted: u64,
    /// How many passes of the dock's rebuild have run.
    pub rebuild_passes: u64,
    /// How often the wallpaper was decoded and blurred, and how often the strips were cut.
    pub glass_renders: u64,
    pub glass_cuts: u64,
    /// How many looks the look thread has taken, and how many it was asked for.
    pub looks: u64,
    pub look_requests: u64,
    /// How often the recycle bin was asked about.
    pub bin_asks: u64,
    /// Overlays: openings taken back before they appeared, shows found dismissed after the window was
    /// shown, windows found on screen without being shown, and openings put away at the end of `begin`.
    pub overlay_take_backs: u64,
    pub overlay_late_hides: u64,
    pub overlay_stray_hides: u64,
    pub overlay_begin_hides: u64,
    /// The panel's page: listening, shows kept back until it was, and kept shows sent when it said so.
    pub panel_listening: bool,
    pub panel_shows_held_back: u64,
    pub panel_shows_resent: u64,
    /// The dock's pointer loop: an icon is held now, releases told to the page, looks that kept the dock in view.
    pub pointer_held: bool,
    pub drag_releases: u64,
    pub held_keeps: u64,
    /// How many times a corner of a display was asked for.
    pub corners: u64,
    /// Icons: pictures kept and their weight, helper threads alive, lookups started and overrun, and
    /// requests answered with a stand-in at once for a slow key or for want of a helper.
    pub icons_cached: usize,
    pub icons_bytes: usize,
    pub icon_helpers: usize,
    pub icon_lookups: u64,
    pub icon_overruns: u64,
    pub icon_slow_skips: u64,
    pub icon_busy_skips: u64,
    /// Icons, after those: helpers the worker stopped waiting for, scopes remembered and how many are
    /// stuck, resting and patient, keys owed a better picture, keys told to the pages, lookups whose place
    /// was not there at once, and keys that could not be owed for want of room.
    pub icon_overdue: usize,
    pub icon_scopes: usize,
    pub icon_stuck: usize,
    pub icon_resting: usize,
    pub icon_patient: usize,
    pub icons_owed: usize,
    pub icons_told: u64,
    pub icon_gone: u64,
    pub icon_owed_lost: u64,
    /// Starts of programs that wait on a thread of their own now, and starts dropped for want of a place.
    pub starts_under_way: usize,
    pub starts_dropped: u64,
    /// Starts whose place was given up after three minutes, and new starts that Windows refused.
    pub starts_abandoned: u64,
    pub starts_failed: u64,
    /// Things handed to Windows to open or show: under way now, dropped for want of a place, places given
    /// up, ended well, ended badly.
    pub opens_under_way: usize,
    pub opens_dropped: u64,
    pub opens_abandoned: u64,
    pub opens_done: u64,
    pub opens_failed: u64,
    /// Files found by name: requests taken, searches run, answers sent, results thrown away as stale, the
    /// number of the kept set and how many hits it holds, the last note, requests left, requests replaced
    /// before they were taken, and warm-ups.
    pub find_taken: u64,
    pub find_searches: u64,
    pub find_sent: u64,
    pub find_stale: u64,
    pub find_set: u64,
    pub find_kept: usize,
    pub find_note: &'static str,
    pub find_asked: u64,
    pub find_replaced: u64,
    pub find_warm_ups: u64,
    /// The dry switch (`WOWOS_DRY`) is on: nothing outward is done in this run.
    pub dry: bool,
}

/// The same facts `--report` prints, as an answer. It reads only; it runs off the main thread
/// because some of what it reads waits on the windows of this program.
#[cfg(debug_assertions)]
#[tauri::command(async)]
pub fn debug_report(shared: Core) -> DebugReport {
    let flow = shared.flow();
    let (glass_renders, glass_cuts) = shared.glass.work_done();
    let look = crate::shell::counts();
    let (take_backs, late_hides, stray_hides, begin_hides) = shared.overlays.repair_counts();
    let (listening, held_back, resent) = shared.panels.counts();
    let (held, releases, held_keeps, corners) = shared.pointer.counts();
    let icons = shared.icons.stats();
    let starts = starts();
    let opens = opener::counts();
    let finds = shared.finder.counts();
    DebugReport {
        lines: crate::report_lines(&shared),
        launching: shared.launching_count(),
        force_asking: force_asking(),
        save_failed: flow.failed,
        saves_written: flow.writes,
        save_pending: flow.pending,
        patches_queued: flow.queued,
        patches_emitted: flow.emitted,
        rebuild_passes: shared.rebuild_passes(),
        glass_renders,
        glass_cuts,
        looks: look.looks,
        look_requests: look.poked,
        bin_asks: look.bin_asks,
        overlay_take_backs: take_backs,
        overlay_late_hides: late_hides,
        overlay_stray_hides: stray_hides,
        overlay_begin_hides: begin_hides,
        panel_listening: listening,
        panel_shows_held_back: held_back,
        panel_shows_resent: resent,
        pointer_held: held,
        drag_releases: releases,
        held_keeps,
        corners,
        icons_cached: icons.cached,
        icons_bytes: icons.bytes,
        icon_helpers: icons.helpers,
        icon_lookups: icons.lookups,
        icon_overruns: icons.overruns,
        icon_slow_skips: icons.slow_skips,
        icon_busy_skips: icons.busy_skips,
        icon_overdue: icons.overdue,
        icon_scopes: icons.scopes,
        icon_stuck: icons.stuck,
        icon_resting: icons.resting,
        icon_patient: icons.patient,
        icons_owed: icons.owed,
        icons_told: icons.told,
        icon_gone: icons.gone,
        icon_owed_lost: icons.owed_lost,
        starts_under_way: starts.under_way,
        starts_dropped: starts.dropped,
        starts_abandoned: starts.abandoned,
        starts_failed: starts.failed,
        opens_under_way: opens.under_way,
        opens_dropped: opens.dropped,
        opens_abandoned: opens.abandoned,
        opens_done: opens.done,
        opens_failed: opens.failed,
        find_taken: finds.taken,
        find_searches: finds.searches,
        find_sent: finds.sent,
        find_stale: finds.stale,
        find_set: finds.set,
        find_kept: finds.kept,
        find_note: finds.note,
        find_asked: finds.asked,
        find_replaced: finds.replaced,
        find_warm_ups: finds.warm_ups,
        dry: dry::is_on(),
    }
}

/// Makes the program believe the panel's page has not said it is listening, as it would be for a
/// page that has just loaded or been reloaded. A panel asked for after this is kept back; the
/// panel page's own `surface_loaded` (called from that page) sends it. Development builds only, for
/// the test of a show asked for before the page listens, which the real start-up makes a matter of
/// milliseconds.
#[cfg(debug_assertions)]
#[tauri::command]
pub fn debug_panel_page_lost(shared: Core) {
    shared.panels.page_lost();
}

/// Plays a step of the App Switcher (`begin`, `next`, `let go` and so on) without a key, for a test on a computer that someone uses. Off the
/// main thread, as the steps of the keys are. Development builds only, and only in a dry run.
#[cfg(debug_assertions)]
#[tauri::command(async)]
pub fn debug_switcher(shared: Core, step: String) -> Result<(), String> {
    shared.switcher.played(shared.inner(), &step)
}

#[cfg(test)]
mod tests {
    use super::*;
    use wowos_shell::tracker::{AppMeta, Front};

    #[test]
    fn what_follows_a_change_is_told_from_the_settings_just_before_and_just_after() {
        let before = Settings::default();
        assert_eq!(follows(&before, &before), Follows::default(), "no change follows nothing");

        // Finding files switched off: the finder lets go of what it found. Switched on is not that.
        let mut off = before.clone();
        off.search.files = false;
        assert_eq!(follows(&before, &off), Follows { files_off: true, ..Follows::default() });
        assert_eq!(follows(&off, &before), Follows::default());

        // A taskbar that was shown for now goes by its switch again, whichever way it was turned.
        for edit in [|settings: &mut Settings| settings.general.hide_taskbar = false, |settings: &mut Settings| settings.general.in_place = true] {
            let mut after = before.clone();
            edit(&mut after);
            assert_eq!(follows(&before, &after), Follows { taskbar: true, ..Follows::default() });
            assert_eq!(follows(&after, &before), Follows { taskbar: true, ..Follows::default() });
        }

        // Any `wallpaper.*` setting asks the worker of the wallpapers, and nothing else does.
        let edits: [fn(&mut Settings); 3] = [
            |settings| settings.wallpaper.source = wowos_shell::model::WallpaperSource::Drawn,
            |settings| settings.wallpaper.seed += 1,
            |settings| settings.wallpaper.palette = wowos_shell::model::WallpaperPalette::Rose,
        ];
        for edit in edits {
            let mut after = before.clone();
            edit(&mut after);
            assert_eq!(follows(&before, &after), Follows { wallpaper: true, ..Follows::default() });
        }
        let mut other = before.clone();
        other.dock.size += 8;
        other.appearance.motion = wowos_shell::model::Motion::Fewer;
        other.hub.look = wowos_shell::model::HubLook::List;
        assert_eq!(follows(&before, &other), Follows::default(), "the dock, the look and the hub are the look thread's");

        // What can be taken back changed, either way.
        let mut undone = before.clone();
        undone.undo = Some(wowos_shell::journal::Journal { what: wowos_shell::journal::What::Reset, steps: Vec::new() });
        assert_eq!(follows(&before, &undone), Follows { undo: true, ..Follows::default() });
        assert_eq!(follows(&undone, &before), Follows { undo: true, ..Follows::default() });

        // Several at once follow together.
        let mut all = off.clone();
        all.wallpaper.seed += 1;
        all.undo = undone.undo.clone();
        assert_eq!(follows(&before, &all), Follows { files_off: true, undo: true, wallpaper: true, ..Follows::default() });

        // Search was told to stop remembering: that, and only that, forgets what it has learned.
        let mut learning = before.clone();
        learning.search.learn = true;
        assert_eq!(follows(&learning, &before), Follows { learn_off: true, ..Follows::default() });
        assert_eq!(follows(&before, &learning), Follows::default(), "switching it on forgets nothing");
        assert_eq!(follows(&learning, &learning), Follows::default());
    }

    #[test]
    fn looks_tried_one_after_the_other_are_taken_back_with_one_undo_and_a_batch_without_the_word_is_not_kept() {
        let size = |value: u32| [change("dock.size", serde_json::json!(value)), change("dock.roundness", serde_json::json!(value / 2))];
        let mut now = Settings::default();
        let first = now.clone();
        assert!(apply_all(&mut now, &size(40), Some(journal::What::Style)));
        assert!(apply_all(&mut now, &size(60), Some(journal::What::Style)));
        let kept = now.undo.clone().expect("a look is kept");
        assert_eq!(kept.what, journal::What::Style);
        assert_eq!(kept.names(), ["dock.size", "dock.roundness"]);
        journal::undo(&mut now);
        assert_eq!(now, first, "back to what there was before the first look");
        // Without the word nothing is kept, and a journal that is there is left as it is.
        let mut plain = Settings::default();
        assert!(apply_all(&mut plain, &size(40), None));
        assert!(plain.undo.is_none());
        assert!(apply_all(&mut now, &size(40), Some(journal::What::Style)));
        let held = now.undo.clone();
        assert!(apply_all(&mut now, &[change("hub.look", serde_json::json!("list"))], None));
        assert_eq!(now.undo, held);
        assert_eq!(journal::What::of_word("style"), Some(journal::What::Style));
        assert_eq!(journal::What::of_word("reset"), None, "a page cannot ask for the journal of a reset or of a file");
    }

    fn drawn_settings() -> Settings {
        let mut settings = Settings::default();
        settings.wallpaper.source = WallpaperSource::Drawn;
        settings
    }

    /// What `set_setting` makes of one request, as it tries it.
    fn says_drawn_one(before: &Settings, path: &str, value: serde_json::Value) -> bool {
        says_drawn(before, |base| {
            let mut made = base.clone();
            settings::apply(&mut made, path, value.clone())?;
            Ok(made)
        })
    }

    #[test]
    fn a_request_says_drawn_when_it_makes_the_source_drawn_whatever_the_source_is_now_and_however_the_path_is_spelled() {
        let drawn = || serde_json::json!("drawn");
        for before in [Settings::default(), drawn_settings()] {
            assert!(says_drawn_one(&before, "wallpaper.source", drawn()), "{:?}", before.wallpaper.source);
            assert!(says_drawn_one(&before, "wallpaper/source", drawn()), "the pointer's own way of spelling the path");
            assert!(!says_drawn_one(&before, "wallpaper.source", serde_json::json!("windows")));
            // The source is not named, so the request says nothing of it, although it may be `drawn` already.
            assert!(!says_drawn_one(&before, "wallpaper.seed", serde_json::json!(7)));
            assert!(!says_drawn_one(&before, "wallpaper.design", serde_json::json!("silk")));
            // A request that is refused says nothing.
            assert!(!says_drawn_one(&before, "wallpaper.source", serde_json::json!("folder")));
            assert!(!says_drawn_one(&before, "wallpaper.nothing", drawn()));
            // A batch is judged on what it makes: the click on a card is the design and the source together; the last word counts.
            let batch = |changes: &[(&str, serde_json::Value)]| {
                let changes: Vec<Change> = changes.iter().map(|(path, value)| change(path, value.clone())).collect();
                says_drawn(&before, |base| trial_of(base, &changes))
            };
            assert!(batch(&[("wallpaper.design", serde_json::json!("haze")), ("wallpaper.source", drawn())]));
            assert!(batch(&[("wallpaper.source", serde_json::json!("windows")), ("wallpaper.source", drawn())]));
            assert!(!batch(&[("wallpaper.source", drawn()), ("wallpaper.source", serde_json::json!("windows"))]));
            assert!(!batch(&[("wallpaper.design", serde_json::json!("haze")), ("dock.size", serde_json::json!(64))]));
            assert!(!batch(&[("wallpaper.source", drawn()), ("wallpaper.design", serde_json::json!("nowhere"))]), "one that is refused takes the batch");
        }
    }

    #[test]
    fn a_click_on_the_chosen_design_is_a_write_of_drawn_that_changes_nothing_of_the_wallpaper() {
        let (now, windows) = (drawn_settings(), Settings::default());
        assert!(chosen_again(&now, &now, true));
        // Not a write of `drawn`, although the source is that.
        assert!(!chosen_again(&now, &now, false));
        // The source was `windows`: it changes, and the worker hears of it through `after_change`, so this is no second call.
        let mut after = windows.clone();
        after.wallpaper.source = WallpaperSource::Drawn;
        assert!(!chosen_again(&windows, &after, true));
        assert!(!chosen_again(&windows, &windows, true), "nothing is drawn where nothing is chosen");
        // Another part of the wallpaper changed with it: the worker has heard of that.
        let edits: [fn(&mut Settings); 4] = [
            |settings| settings.wallpaper.design = wowos_shell::model::WallpaperDesign::Silk,
            |settings| settings.wallpaper.palette = wowos_shell::model::WallpaperPalette::Rose,
            |settings| settings.wallpaper.scheme = wowos_shell::model::WallpaperScheme::Dark,
            |settings| settings.wallpaper.seed += 1,
        ];
        for edit in edits {
            let mut after = now.clone();
            edit(&mut after);
            assert!(!chosen_again(&now, &after, true));
            assert!(follows(&now, &after).wallpaper);
        }
        // A change of something else is none of it.
        let mut other = now.clone();
        other.dock.size += 8;
        assert!(chosen_again(&now, &other, true), "what else changes with it is not the wallpaper's");
        assert!(!follows(&now, &now).wallpaper, "and the worker has heard nothing: that is the gap that the call closes");
    }

    /// The names of the functions of `code` that have a line with `call` in them; the line that defines a function does not count.
    fn callers_of(code: &str, call: &str) -> Vec<String> {
        let (mut name, mut found) = (String::new(), Vec::new());
        for line in code.lines().filter(|line| !line.trim_start().starts_with("//")) {
            if starts_function(line) {
                name = line.split("fn ").nth(1).and_then(|rest| rest.split(['(', '<']).next()).unwrap_or("").to_owned();
                continue;
            }
            if line.contains(call) && !found.contains(&name) {
                found.push(name.clone());
            }
        }
        found.sort();
        found
    }

    #[test]
    fn only_the_two_commands_that_a_page_writes_with_can_draw_a_picture_by_a_click_on_the_chosen_design() {
        let sample = "fn a() {\n    after_choice(x);\n}\npub fn after_choice(y: u8) {\n    z();\n}\nfn c() {\n    // after_choice(w);\n    after_choice(v);\n}\n";
        assert_eq!(callers_of(sample, "after_choice("), ["a", "c"], "the check sees a call, and not the definition or a comment");
        let files = program_code();
        let commands = &files.iter().find(|(name, _)| name == "commands.rs").expect("commands.rs").1;
        assert_eq!(callers_of(commands, "after_choice("), ["change_settings", "set_setting"], "the start, a reset, Undo and an action write no click");
        // The call into the worker is made there and nowhere else (the one in `wallpapers.rs` is the way through to the worker's own).
        let calls: Vec<(&str, Vec<String>)> = files
            .iter()
            .map(|(name, code)| (name.as_str(), callers_of(code, ".chosen_again(")))
            .filter(|(_, callers)| !callers.is_empty())
            .collect();
        assert_eq!(calls, [("commands.rs", vec!["after_choice".to_owned()]), ("wallpapers.rs", vec!["chosen_again".to_owned()])]);
    }

    /// The start of a function, a method too (a line that is indented by the `impl` it stands in) or, in `run_action`, of one action: from
    /// there on nothing has been asked yet.
    fn starts_anew(line: &str) -> bool {
        starts_function(line) || (line.starts_with("        \"") && line.contains(" => "))
    }

    fn starts_function(line: &str) -> bool {
        ["fn ", "pub fn ", "async fn ", "pub async fn ", "pub(crate) fn "].iter().any(|start| line.trim_start().starts_with(start))
    }

    /// The part of a source file that is not its tests.
    fn code_of(source: &str) -> String {
        let source = source.replace("\r\n", "\n");
        source.split("\n#[cfg(test)]\nmod tests {").next().unwrap_or_default().to_owned()
    }

    /// What a pass over some code found: how many calls that act outward, how many callers of what acts only for one that has asked, and
    /// each call that was not asked for first.
    struct Dry {
        found: usize,
        callers: usize,
        breaches: Vec<String>,
    }

    /// Goes through `code` line by line. A line that calls one of `outward` must have `dry::would(` before it (or `dry_action("`, which
    /// is the same for an action) in the same function, or in `run_action` in the same action; and a function that is named in `asked_for`
    /// acts only for the callers named beside it, which must have asked first.
    fn dry_check(code: &str, outward: &[&str], asked_for: &[(&str, &str)]) -> Dry {
        let mut dry = Dry { found: 0, callers: 0, breaches: Vec::new() };
        let (mut name, mut so_far) = ("", String::new());
        for line in code.lines().filter(|line| !line.trim_start().starts_with("//")) {
            if starts_anew(line) {
                so_far.clear();
                if starts_function(line) {
                    name = line.split("fn ").nth(1).and_then(|rest| rest.split(['(', '<']).next()).unwrap_or("");
                }
            }
            so_far.push_str(line);
            let asked = so_far.contains("dry::would(") || so_far.contains("dry_action(\"");
            if outward.iter().any(|call| line.contains(call)) && !asked_for.iter().any(|(called, _)| called.strip_suffix('(') == Some(name)) {
                dry.found += 1;
                if !asked {
                    dry.breaches.push(format!("in {name}, not behind the dry switch: {}", line.trim()));
                }
            }
            for (_, caller) in asked_for.iter().filter(|(called, caller)| name == *caller && line.contains(called)) {
                dry.callers += 1;
                if !asked {
                    dry.breaches.push(format!("{caller} acts without having asked"));
                }
            }
        }
        dry
    }

    /// The calls of `wallpaper_change` that act on the computer, written as `wallpapers.rs` is to call them: with the name of the module
    /// in front, so that a test that reads the file cannot be got round by importing them bare.
    const WALLPAPER_ACTS: [&str; 5] = ["set_picture", "set_folder_show", "put_back", "save_copy", "show_in_folder"];

    fn wallpaper_calls() -> Vec<String> {
        WALLPAPER_ACTS.iter().map(|name| format!("wallpaper_change::{name}(")).collect()
    }

    /// Each place where one of the calls that act is named without the module in front: imported or called bare. Strings are left out.
    fn bare_wallpaper_calls(code: &str) -> Vec<String> {
        let mut bare = Vec::new();
        for line in code.lines().filter(|line| !line.trim_start().starts_with("//")) {
            let outside: String = line.split('"').step_by(2).collect::<Vec<_>>().join(" ");
            for name in WALLPAPER_ACTS {
                let mut from = 0;
                while let Some(at) = outside[from..].find(name).map(|at| at + from) {
                    from = at + name.len();
                    let word = !outside[..at].ends_with(|c: char| c.is_alphanumeric() || c == '_') && !outside[from..].starts_with(|c: char| c.is_alphanumeric() || c == '_');
                    let qualified = outside[..at].ends_with("wallpaper_change::") || outside[..at].trim_end().ends_with("fn");
                    if word && !qualified {
                        bare.push(format!("{name} without the module in front: {}", line.trim()));
                    }
                }
            }
        }
        bare
    }

    /// Reads this very file: a call that acts on something that is not the program's own must stand behind
    /// the dry switch. One that was added without it would act on the computer of whoever runs a test.
    /// Bringing a window to the front is not among them: that is no more than a click on it does.
    #[test]
    fn every_outward_call_of_the_commands_asks_the_dry_switch_first() {
        const OUTWARD: [&str; 28] = [
            "open_with::open(",
            "control::minimize(",
            "control::close(",
            "control::start_app(",
            "control::open",
            "control::reveal(",
            "control::run(",
            "control::terminate(",
            "control::toggle_topmost(",
            "control::arrange(",
            "control::send_keys(",
            "control::toggle_desktop(",
            "appearance::set_theme(",
            "actions::lock(",
            "actions::sleep(",
            "actions::restart(",
            "actions::shut_down(",
            "actions::sign_out(",
            "actions::empty_bin(",
            "Command::SetVolume(",
            "Command::ToggleMute",
            "Command::SetBrightness(",
            "Command::Media(",
            "Command::KeepAwake(",
            "Command::ChooseOutput(",
            "Command::SetAppVolume(",
            "Command::MuteApp(",
            "radios::switch(",
        ];
        // These act only for a caller that has asked already, which is looked at below.
        const ASKED_FOR: [(&str, &str); 2] = [("open_app(", "started"), ("force_quit(", "quit_app")];
        let dry = dry_check(&code_of(include_str!("commands.rs")), &OUTWARD, &ASKED_FOR);
        assert!(dry.breaches.is_empty(), "{:#?}", dry.breaches);
        // So that a change of how this file is written cannot make the test look at nothing.
        assert!(dry.found >= 24, "only {} outward calls were found", dry.found);
        assert_eq!(dry.callers, ASKED_FOR.len());
    }

    /// The windows that have the person choose a file or a folder (`folders::choose(`) are shown from one function of `settings_file.rs`, which
    /// asks the dry switch first, and nowhere else; and what the program writes or deletes that is the person's own file and not the
    /// program's profile (the list of what Search is used to open, the folder of the wallpaper pictures), asks it too.
    #[test]
    fn every_window_that_has_the_person_choose_and_every_file_of_the_second_round_asks_the_dry_switch_first() {
        let files = program_code();
        let mut found = Vec::new();
        for (name, code) in &files {
            let dry = dry_check(code, &["folders::choose("], &[]);
            assert!(dry.breaches.is_empty(), "{name}: {:#?}", dry.breaches);
            if dry.found > 0 {
                found.push((name.as_str(), dry.found));
            }
        }
        assert_eq!(found, [("settings_file.rs", 1)], "one window, in one function");
        let code = |wanted: &str| files.iter().find(|(name, _)| name == wanted).map(|(_, code)| code.clone()).expect("the file is there");
        let used = dry_check(&code("used.rs"), &["std::fs::remove_file(", "keep(&self.path()"], &[]);
        assert!((used.found, used.breaches.len()) == (2, 0), "{:#?}", used.breaches);
        let folder = dry_check(&code("settings_file.rs"), &["std::fs::write(&path"], &[]);
        assert!((folder.found, folder.breaches.len()) == (1, 0), "{:#?}", folder.breaches);
    }

    /// The code of every source file of the program, by its name: a call of `wallpaper_change` may stand in any of them, and a test that
    /// reads one file would not see it in another.
    fn program_code() -> Vec<(String, String)> {
        let folder = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut files: Vec<(String, String)> = std::fs::read_dir(folder)
            .expect("the sources of the program can be read")
            .filter_map(Result::ok)
            .filter(|entry| entry.path().extension().is_some_and(|extension| extension == "rs"))
            .filter_map(|entry| Some((entry.file_name().to_string_lossy().into_owned(), code_of(&std::fs::read_to_string(entry.path()).ok()?))))
            .collect();
        files.sort();
        files
    }

    /// The same for everything that acts through `wallpaper_change`: setting a picture, putting one back, writing a copy into Pictures and
    /// showing it in its folder. Whatever else a wallpaper does is the program's own. Every source file is read, so that a call that is put
    /// into `main.rs`, `shell.rs` or a module of its own is held to it as `wallpapers.rs` is. A file that does not name the module cannot
    /// call into it, and is not looked at further; each that does is looked at as a whole.
    #[test]
    fn every_outward_call_of_the_wallpapers_asks_the_dry_switch_first() {
        let calls = wallpaper_calls();
        let outward: Vec<&str> = calls.iter().map(String::as_str).collect();
        let files = program_code();
        let mut naming = Vec::new();
        for (name, code) in files.iter().filter(|(_, code)| code.contains("wallpaper_change")) {
            naming.push(name.as_str());
            let dry = dry_check(code, &outward, &[]);
            assert!(dry.breaches.is_empty(), "{name}: {:#?}", dry.breaches);
            assert_eq!(bare_wallpaper_calls(code), Vec::<String>::new(), "{name}: call them as `wallpaper_change::name(`");
        }
        // So that the test cannot come to look at nothing: the files are found, and the seam of the wallpapers is one of those that name the module.
        assert!(files.len() >= 20, "only {} source files were read", files.len());
        assert!(naming.contains(&"wallpapers.rs"), "{naming:?}");
        // Which names there are is `wallpaper_change.rs`'s to say, and a name that it no longer has is one that this does not guard.
        let library = include_str!("../../crates/wowos-shell/src/wallpaper_change.rs");
        for name in WALLPAPER_ACTS {
            assert!(library.contains(&format!("pub fn {name}(")), "wallpaper_change has no {name}");
        }
    }

    /// The check itself, since the wallpapers do not act yet and so find nothing: it sees each call that will act, sees what comes before
    /// it, and sees a call that is named without the module.
    #[test]
    fn the_dry_check_for_the_wallpapers_sees_what_acts_and_what_has_asked() {
        let calls = wallpaper_calls();
        let outward: Vec<&str> = calls.iter().map(String::as_str).collect();
        for name in WALLPAPER_ACTS {
            let asked = format!("fn act() {{\n    if !dry::would(\"do it\") {{\n        wallpaper_change::{name}(a, b);\n    }}\n}}\n");
            let dry = dry_check(&asked, &outward, &[]);
            assert_eq!((dry.found, dry.breaches.len()), (1, 0), "{name}");
            let unasked = format!("fn act() {{\n    wallpaper_change::{name}(a, b);\n}}\n");
            let dry = dry_check(&unasked, &outward, &[]);
            assert_eq!((dry.found, dry.breaches.len()), (1, 1), "{name}");
            // Asked in another function does not count.
            let elsewhere = format!("fn ask() {{\n    dry::would(\"x\");\n}}\nfn act() {{\n    wallpaper_change::{name}(a, b);\n}}\n");
            assert_eq!(dry_check(&elsewhere, &outward, &[]).breaches.len(), 1, "{name}");
            assert!(bare_wallpaper_calls(&asked).is_empty(), "{name}");
            assert_eq!(bare_wallpaper_calls(&format!("fn act() {{\n    {name}(a, b);\n}}\n")).len(), 1, "{name}");
            assert_eq!(bare_wallpaper_calls(&format!("use wowos_shell::wallpaper_change::{{self, {name}}};\n")).len(), 1, "{name}");
        }
        // A method of an `impl` is a function like another: what was asked in the method before it does not count, and what is asked in it does.
        let method = |first: &str, second: &str| format!("impl Engine {{\n    fn first(&self) {{\n{first}\n    }}\n\n    fn second(&self) {{\n{second}\n    }}\n}}\n");
        let guard = "        if dry::would(\"x\") { return; }";
        let act = "        wallpaper_change::set_picture(a, b, c, d);";
        let elsewhere = dry_check(&method(guard, act), &outward, &[]);
        assert_eq!((elsewhere.found, elsewhere.breaches.len()), (1, 1), "{:?}", elsewhere.breaches);
        assert!(elsewhere.breaches[0].starts_with("in second,"), "{:?}", elsewhere.breaches);
        let asked = dry_check(&method("", &format!("{guard}\n{act}")), &outward, &[]);
        assert_eq!((asked.found, asked.breaches.len()), (1, 0));
        // Words that only contain a name, a name in a text, and the definition of a function of that name are not calls.
        let harmless = "fn put_back() {}\nlet unput_back_all = 1;\nlog::info!(\"put_back failed\");\nuse wowos_shell::wallpaper_change::{self, NO_COPY};\n";
        assert_eq!(bare_wallpaper_calls(harmless), Vec::<String>::new());
    }

    #[test]
    fn only_settings_pages_and_web_addresses_may_be_opened() {
        assert!(may_open("ms-settings:display"));
        assert!(may_open("https://example.com/search?q=a+b"));
        assert!(may_open("HTTP://example.com"));
        assert!(!may_open("file:///C:/Windows/System32/cmd.exe"));
        assert!(!may_open(r"C:\Windows\System32\cmd.exe"));
        assert!(!may_open("shell:AppsFolder\\x"));
        assert!(!may_open("ms-settings:display\" & calc"));
        assert!(!may_open("javascript:alert(1)"));
    }

    // What Settings is told about the file -------------------------------------------------------------

    #[test]
    fn info_says_whether_the_last_write_of_the_settings_failed_as_save_failed() {
        let info = |failed| {
            serde_json::to_value(Info {
                version: "1",
                safe: false,
                mode: "full",
                desk: crate::desk::Report::default(),
                save: SaveStatus { save_failed: failed },
                undo: None,
                trial_left: None,
            })
            .unwrap()
        };
        assert_eq!(info(true)["saveFailed"], true);
        assert_eq!(info(false)["saveFailed"], false);
        // Beside the fields that were there, which keep their names.
        for field in ["version", "safe", "mode", "taskbar", "shortcut", "overviewShortcut", "appShortcut", "winKey", "trialLeft"] {
            assert!(info(true).get(field).is_some(), "{field}");
        }
        assert_eq!(info(true)["trialLeft"], serde_json::Value::Null, "no trial runs: the field is there, and is null");
        assert!(info(true).get("trial").is_none(), "what the pages hear changes by is not sent");
        assert!(info(true).get("save_failed").is_none(), "no field under the Rust name");
    }

    #[test]
    fn info_says_what_a_reset_changed_and_nothing_when_there_is_nothing_to_take_back() {
        let said = |undo| {
            serde_json::to_value(Info {
                version: "1",
                safe: false,
                mode: "full",
                desk: crate::desk::Report::default(),
                save: SaveStatus { save_failed: false },
                undo,
                trial_left: None,
            })
            .unwrap()
        };
        assert_eq!(said(None)["undo"], serde_json::Value::Null, "the field is there, and is null");
        let mut settings = Settings::default();
        settings.dock.size = 72;
        settings.bar.height = 30;
        journal::reset(&mut settings, &["dock.size".to_owned(), "bar.height".to_owned()]).unwrap();
        let held = settings.undo.unwrap();
        let told = said(Some(UndoInfo { what: held.what, names: held.names() }));
        assert_eq!(told["undo"], serde_json::json!({ "what": "reset", "names": ["dock.size", "bar.height"] }));
    }

    // Made-up desktops --------------------------------------------------------------------------

    fn window(id: isize, minimized: bool) -> WindowSnapshot {
        WindowSnapshot { id, title: String::new(), minimized }
    }

    fn app(id: &str, windows: Vec<WindowSnapshot>) -> AppSnapshot {
        AppSnapshot {
            meta: AppMeta { id: id.to_owned(), name: format!("name of {id}"), aumid: None, exe: None, elevated: false },
            attention: false,
            windows,
        }
    }

    /// Two apps: `a` with windows 100 and 101 (101 minimised), `b` with window 200; `front` in front.
    fn desktop(front: Option<isize>) -> Snapshot {
        Snapshot {
            apps: vec![app("a", vec![window(100, false), window(101, true)]), app("b", vec![window(200, false)])],
            front: Front { window: front, ..Front::default() },
            ..Snapshot::default()
        }
    }

    // What asking for an app that is running does --------------------------------------------------

    /// `forward` for the app `id` of `snapshot`, with the window nearest the front being `used`.
    fn asked_for(snapshot: &Snapshot, id: &str, click: bool, minimize: bool, used: isize) -> Option<Forward> {
        let app = snapshot.apps.iter().find(|a| a.meta.id == id).expect("in the made-up desktop");
        forward(app, &snapshot.front, click, minimize, |windows| windows.contains(&used).then_some(used))
    }

    #[test]
    fn an_app_asked_for_by_name_comes_forward_and_is_never_put_away() {
        for minimize in [false, true] {
            // Not in front: the window of it that was used last, minimised or not.
            assert_eq!(asked_for(&desktop(Some(200)), "a", false, minimize, 101), Some(Forward::Show(101)));
            assert_eq!(asked_for(&desktop(None), "b", false, minimize, 200), Some(Forward::Show(200)));
            // In front already, with one window and with two: that window, and not the next one.
            assert_eq!(asked_for(&desktop(Some(200)), "b", false, minimize, 200), Some(Forward::Show(200)));
            assert_eq!(asked_for(&desktop(Some(100)), "a", false, minimize, 101), Some(Forward::Show(100)));
        }
    }

    #[test]
    fn a_click_on_the_icon_of_an_app_that_is_not_in_front_brings_it_forward() {
        for minimize in [false, true] {
            assert_eq!(asked_for(&desktop(Some(200)), "a", true, minimize, 100), Some(Forward::Show(100)));
            assert_eq!(asked_for(&desktop(None), "b", true, minimize, 200), Some(Forward::Show(200)));
        }
    }

    #[test]
    fn a_click_on_the_icon_of_the_app_in_front_steps_through_its_windows_or_minimises_the_only_one() {
        for minimize in [false, true] {
            // The next one, also when that one is minimised, and round again from the last.
            assert_eq!(asked_for(&desktop(Some(100)), "a", true, minimize, 100), Some(Forward::Show(101)));
            let both = Snapshot { apps: vec![app("a", vec![window(100, false), window(101, false)])], ..desktop(Some(101)) };
            assert_eq!(asked_for(&both, "a", true, minimize, 101), Some(Forward::Show(100)));
        }
        assert_eq!(asked_for(&desktop(Some(200)), "b", true, true, 200), Some(Forward::Minimize(200)));
        assert_eq!(asked_for(&desktop(Some(200)), "b", true, false, 200), Some(Forward::Show(200)), "the setting is off");
    }

    /// A program started minimised has the keyboard: Windows calls its window the one in front, and nobody sees it.
    #[test]
    fn an_app_whose_window_in_front_is_minimised_comes_back_with_a_click() {
        for click in [false, true] {
            assert_eq!(asked_for(&desktop(Some(101)), "a", click, true, 100), Some(Forward::Show(100)));
            let alone = Snapshot { apps: vec![app("c", vec![window(300, true)])], ..desktop(Some(300)) };
            assert_eq!(asked_for(&alone, "c", click, true, 300), Some(Forward::Show(300)));
        }
    }

    #[test]
    fn an_app_without_windows_has_nothing_to_bring_forward() {
        assert_eq!(forward(&app("d", vec![]), &Front::default(), true, true, |_| None), None);
    }

    // Which window a page means -----------------------------------------------------------------

    #[test]
    fn a_named_window_must_be_one_the_tracker_lists() {
        let snapshot = desktop(None);
        for id in [100, 101, 200] {
            assert_eq!(target_window(&snapshot, Some(id)), Target::Window(id as isize), "{id}");
        }
    }

    #[test]
    fn a_number_that_is_not_a_listed_window_is_stale() {
        let snapshot = desktop(Some(100));
        // Made up, the broadcast handle, null, negative, and the largest and smallest numbers.
        for id in [1, 99, 102, 65535, 0, -1, -100, i64::MAX, i64::MIN] {
            assert_eq!(target_window(&snapshot, Some(id)), Target::Stale, "{id}");
        }
    }

    #[test]
    fn nothing_listed_means_every_number_is_stale() {
        let snapshot = Snapshot::default();
        assert_eq!(target_window(&snapshot, Some(100)), Target::Stale);
        assert_eq!(target_window(&snapshot, Some(0)), Target::Stale);
    }

    #[test]
    fn no_window_named_means_the_one_in_front() {
        assert_eq!(target_window(&desktop(Some(200)), None), Target::Window(200));
        assert_eq!(target_window(&desktop(Some(101)), None), Target::Window(101));
    }

    #[test]
    fn no_window_named_and_none_in_front_is_nothing_to_do() {
        assert_eq!(target_window(&desktop(None), None), Target::NoFront);
        assert_eq!(target_window(&Snapshot::default(), None), Target::NoFront);
    }

    #[test]
    fn a_front_window_that_the_tracker_does_not_list_is_not_trusted_either() {
        // The front must be one of the listed windows, like any other.
        assert_eq!(target_window(&desktop(Some(300)), None), Target::Stale);
        assert_eq!(target_window(&desktop(Some(65535)), None), Target::Stale);
        assert_eq!(target_window(&desktop(Some(0)), None), Target::Stale);
    }

    // Key chords --------------------------------------------------------------------------------

    #[test]
    fn the_chords_the_menus_show_may_be_sent() {
        for chord in control::MENU_CHORDS {
            assert!(chord_allowed(chord), "{chord}");
        }
        assert!(chord_allowed("ctrl+shift+n"));
        assert!(chord_allowed("Shift+Ctrl+S"));
        assert!(chord_allowed("F5"));
        assert!(chord_allowed("Ctrl+F12"));
    }

    #[test]
    fn nothing_else_may_be_sent() {
        for chord in [
            "Win+R", "Win", "Alt+F4", "Alt+Space", "Ctrl+Alt+Delete", "Ctrl+Esc", "Ctrl+Shift+Esc", "Ctrl+Enter", "Ctrl+Win+D",
            "R", "Enter", "Space", "Esc", "a", "1", "Shift+A", "Ctrl+E", "Ctrl+", "+", "", "  ", "Ctrl+Plus+Plus", "Banana",
            "Ctrl+F99", "F0",
        ] {
            assert!(!chord_allowed(chord), "{chord:?}");
        }
    }

    // The pins ------------------------------------------------------------------------------------

    fn pins(ids: &[&str]) -> Vec<String> {
        ids.iter().map(|id| id.to_string()).collect()
    }

    fn with_pins(ids: &[&str]) -> Settings {
        let mut settings = Settings::default();
        settings.dock.pins = pins(ids);
        settings
    }

    #[test]
    fn the_sign_in_list_is_asked_to_change_when_the_result_differs_by_any_spelling_of_the_path() {
        let before = Settings::default();
        assert!(!before.general.start_at_login);
        for path in ["general.startAtLogin", "general/startAtLogin"] {
            let mut after = before.clone();
            if settings::apply(&mut after, path, serde_json::json!(true)).is_err() {
                // A spelling the library does not take cannot change anything either.
                assert_eq!(sign_in_change(&before, &after), None, "{path}");
                continue;
            }
            assert_eq!(sign_in_change(&before, &after), Some(true), "{path}");
            let mut off = after.clone();
            settings::apply(&mut off, path, serde_json::json!(false)).unwrap();
            assert_eq!(sign_in_change(&after, &off), Some(false), "{path}");
            assert_eq!(sign_in_change(&after, &after), None, "no change, no asking");
        }
        // Another setting does not touch the list.
        let mut other = before.clone();
        settings::apply(&mut other, "dock.size", serde_json::json!(64)).unwrap();
        assert_eq!(sign_in_change(&before, &other), None);
    }

    #[test]
    fn a_page_cannot_switch_the_kept_taskbar_on_by_any_spelling_but_may_switch_it_off() {
        let before = Settings::default();
        assert!(!before.general.in_place, "off to begin with");
        for path in ["general.inPlace", "general/inPlace"] {
            let mut on = before.clone();
            if settings::apply(&mut on, path, serde_json::json!(true)).is_err() {
                continue;
            }
            assert!(takes_place(&before, &on), "{path}: the library lets it through; the command refuses what it did");
            let mut off = on.clone();
            settings::apply(&mut off, path, serde_json::json!(false)).unwrap();
            assert!(!takes_place(&on, &off), "{path}: off is the person's at any time");
            assert!(!takes_place(&on, &on), "{path}: on again changes nothing");
        }
        let mut other = before.clone();
        settings::apply(&mut other, "general.hideTaskbar", serde_json::json!(false)).unwrap();
        assert!(!takes_place(&before, &other), "the switch of a plain start is another one");
        assert!(IN_PLACE_REFUSED.contains("start_taskbar_trial"), "the refusal says what to use");
    }

    #[test]
    fn a_batch_cannot_switch_the_kept_taskbar_on_and_may_switch_it_off() {
        let before = Settings::default();
        let said = trial_of(&before, &[change("dock.size", serde_json::json!(60)), change("general.inPlace", serde_json::json!(true))]).unwrap_err();
        assert_eq!(said, IN_PLACE_REFUSED, "the batch says what a single change says");
        let mut kept = before.clone();
        kept.general.in_place = true;
        assert!(trial_of(&kept, &[change("general.inPlace", serde_json::json!(true))]).is_ok(), "on where it is on is no change");
        let made = trial_of(&kept, &[change("general.inPlace", serde_json::json!(false))]).unwrap();
        assert!(!made.general.in_place);
        let mut now = kept.clone();
        assert!(apply_all(&mut now, &[change("general.inPlace", serde_json::json!(false))], None));
        assert!(!now.general.in_place);
    }

    #[test]
    fn a_batch_judged_while_the_taskbar_was_kept_does_not_switch_it_on_after_the_person_has_switched_it_off() {
        // The trial saw it on and let "yes" through as no change; by the time the batch is made it is off, and the batch does not skip the question.
        let mut now = Settings::default();
        let changes = [change("general.inPlace", serde_json::json!(true)), change("dock.size", serde_json::json!(60))];
        assert!(apply_all(&mut now, &changes, None));
        assert_eq!((now.general.in_place, now.dock.size), (false, 60));
        // Where it is on it stays on.
        let mut kept = Settings::default();
        kept.general.in_place = true;
        assert!(apply_all(&mut kept, &changes, None));
        assert!(kept.general.in_place);
    }

    #[test]
    fn the_taskbar_is_tried_only_in_the_usual_mode_and_only_while_it_is_there() {
        let mut general = GeneralSettings::default();
        assert_eq!(no_trial_because(Mode::Beside, &general), None);
        assert!(no_trial_because(Mode::Safe, &general).is_some(), "safe mode touches nothing");
        assert!(no_trial_because(Mode::Full, &general).is_some(), "a plain start has no trial");
        general.in_place = true;
        assert!(no_trial_because(Mode::Beside, &general).is_some(), "nothing to try where it is kept away");
        general.hide_taskbar = false;
        assert!(no_trial_because(Mode::Full, &general).is_some());
    }

    #[test]
    fn the_settings_keep_the_taskbar_away_by_the_switch_of_the_start_that_runs() {
        let general = |hide_taskbar, in_place| GeneralSettings { hide_taskbar, in_place, ..GeneralSettings::default() };
        for (hide_taskbar, in_place) in [(false, false), (false, true), (true, false), (true, true)] {
            let general = general(hide_taskbar, in_place);
            assert_eq!(goes_by_settings(Mode::Full, &general), hide_taskbar);
            assert_eq!(goes_by_settings(Mode::Beside, &general), in_place);
            assert!(!goes_by_settings(Mode::Safe, &general));
        }
    }

    #[test]
    fn a_trial_that_is_there_already_is_no_refusal_and_one_that_cannot_start_yet_says_so_in_a_code_the_page_words() {
        assert_eq!(start_answer(Ok(())), Ok(()));
        assert_eq!(start_answer(Err(TrialRefusal::Busy)), Ok(()));
        assert_eq!(start_answer(Err(TrialRefusal::NotRunning)), Err("taskbar-trial:starting".to_owned()));
    }

    #[test]
    fn a_keep_that_comes_too_late_is_refused_and_a_second_one_is_not() {
        assert_eq!(keep_answer(true, true), Ok(()));
        assert_eq!(keep_answer(false, true), Ok(()), "a double click: the taskbar is kept already");
        assert_eq!(keep_answer(false, false), Err("taskbar-trial:over".to_owned()));
    }

    #[test]
    fn a_change_that_leaves_the_pins_alone_is_not_a_change_of_the_pins() {
        let before = with_pins(&["a", "b"]);
        let mut after = before.clone();
        after.dock.size = 64;
        assert!(!pins_changed(&before, &after));
    }

    #[test]
    fn any_change_of_the_pins_is_one() {
        let before = with_pins(&["a", "b"]);
        for list in [&["a"][..], &["b", "a"], &["a", "b", "c"], &[], &["a", "x"]] {
            assert!(pins_changed(&before, &with_pins(list)), "{list:?}");
        }
    }

    #[test]
    fn pins_that_only_needed_tidying_do_not_make_a_change_of_the_pins() {
        // A list the shell holds in memory that the usual tidying would alter (an id twice) is not
        // a change that the page made, when the page changes something else.
        let before = with_pins(&["a", "a", "b"]);
        let mut after = before.clone();
        settings::sanitize(&mut after);
        after.dock.size = 64;
        assert_eq!(after.dock.pins, pins(&["a", "b"]));
        assert!(!pins_changed(&before, &after));
    }

    #[test]
    fn the_pins_cannot_be_set_through_set_setting_by_any_name() {
        let mut settings = with_pins(&["a"]);
        let before = settings.clone();
        settings::apply(&mut settings, "dock.pins", serde_json::json!(["a", r"C:\Windows\System32\cmd.exe"])).unwrap();
        assert!(pins_changed(&before, &settings), "the library lets the path through; the command refuses what it did");
        let mut same = before.clone();
        settings::apply(&mut same, "dock.pins", serde_json::json!(["a"])).unwrap();
        assert!(!pins_changed(&before, &same), "the same list is no change");
        let mut other = before.clone();
        settings::apply(&mut other, "dock.size", serde_json::json!(64)).unwrap();
        assert!(!pins_changed(&before, &other));
    }

    // Several changes at once ---------------------------------------------------------------------

    fn change(path: &str, value: serde_json::Value) -> Change {
        Change { path: path.into(), value }
    }

    /// What one change of `settings` alone is refused with, as `set_setting` words it.
    fn refusal_of_one(before: &Settings, path: &str, value: serde_json::Value) -> String {
        trial_of(before, &[change(path, value)]).unwrap_err()
    }

    #[test]
    fn a_batch_is_made_in_order_on_a_copy_and_leaves_what_it_was_judged_on_alone() {
        let before = with_pins(&["a"]);
        let held = before.clone();
        let trial = trial_of(
            &before,
            &[
                change("dock.size", serde_json::json!(5000)),
                change("dock.size", serde_json::json!(70)),
                change("hub.modules", serde_json::json!(["sound", "zzz", "sound"])),
                change("appearance.glass", serde_json::json!("clear")),
                change("bar.clock24h", serde_json::json!(null)),
            ],
        )
        .unwrap();
        assert_eq!((trial.dock.size, trial.hub.modules.clone(), trial.appearance.glass), (70, pins(&["sound"]), wowos_shell::model::GlassStep::Clear));
        assert_eq!(before, held, "a trial changes nothing");
    }

    #[test]
    fn the_first_change_of_a_batch_that_is_refused_is_the_refusal_and_it_is_the_one_of_a_single_change() {
        let before = with_pins(&["a"]);
        let mixed = [
            change("dock.size", serde_json::json!(64)),
            change("search.webEngine", serde_json::json!("nowhere")),
            change("dock.position", serde_json::json!("diagonal")),
        ];
        let said = trial_of(&before, &mixed).unwrap_err();
        assert_eq!(said, refusal_of_one(&before, "search.webEngine", serde_json::json!("nowhere")));
        assert!(said.starts_with("search.webEngine: unknown variant `nowhere`"), "{said}");
        // The words of a refusal are the library's own, so a change by itself and in a batch say the same.
        for (path, value) in [
            ("dock.nothing", serde_json::json!(1)),
            ("dock", serde_json::json!(1)),
            ("search.shortcut", serde_json::json!("Ctrl+C")),
            ("dock.size", serde_json::json!("big")),
        ] {
            let mut alone = before.clone();
            assert_eq!(refusal_of_one(&before, path, value.clone()), settings::apply(&mut alone, path, value).unwrap_err(), "{path}");
        }
    }

    #[test]
    fn a_batch_names_one_to_sixty_four_changes() {
        let before = with_pins(&[]);
        assert!(trial_of(&before, &[]).is_err());
        let many = |n: usize| (0..n).map(|n| change("dock.size", serde_json::json!(30 + n))).collect::<Vec<_>>();
        // The numbers are written out, so that a change of the limit has to change this too: it is what the contract and the stand-in say.
        assert_eq!(MOST_CHANGES, 64);
        assert_eq!(trial_of(&before, &many(64)).unwrap().dock.size, 30 + 63);
        assert!(trial_of(&before, &many(65)).is_err());
        assert_eq!(trial_of(&before, &many(65)).unwrap_err(), "a change names 1 to 64 settings, not 65");
        assert_eq!(trial_of(&before, &[]).unwrap_err(), "a change names 1 to 64 settings, not 0");
    }

    #[test]
    fn the_pins_and_the_sign_in_list_are_not_a_batchs_to_change_but_what_stays_is_no_change() {
        let mut before = with_pins(&["a", "b"]);
        before.general.start_at_login = true;
        for (path, value) in [
            ("dock.pins", serde_json::json!(["b", "a"])),
            ("dock.pins", serde_json::json!([])),
            ("dock.pins", serde_json::json!(["a", r"C:\Windows\System32\cmd.exe"])),
            ("dock.pins.0", serde_json::json!("c")),
        ] {
            assert_eq!(refusal_of_one(&before, path, value.clone()), "pins change through pin_app", "{path} {value}");
        }
        assert!(refusal_of_one(&before, "general.startAtLogin", serde_json::json!(false)).contains("set_setting"));
        // Also where it is not the first of the batch.
        let later = [change("dock.size", serde_json::json!(60)), change("general.startAtLogin", serde_json::json!(false))];
        assert!(trial_of(&before, &later).is_err());
        // The same list, and the same truth, are no change, as for `set_setting`.
        let kept = [
            change("dock.pins", serde_json::json!(["a", "b"])),
            change("general.startAtLogin", serde_json::json!(true)),
            change("dock.size", serde_json::json!(60)),
        ];
        assert_eq!(trial_of(&before, &kept).unwrap().dock.size, 60);
    }

    #[test]
    fn a_batch_is_made_all_or_none_and_leaves_the_pins_and_the_sign_in_list_as_they_are_now() {
        let mut now = with_pins(&["a", "b"]);
        now.general.start_at_login = true;
        let changes = [change("dock.size", serde_json::json!(60)), change("hub.switches", serde_json::json!(["lock"]))];
        assert!(apply_all(&mut now, &changes, None));
        assert_eq!((now.dock.size, now.hub.switches.clone()), (60, pins(&["lock"])));

        // The pins moved on while the trial was judged: the batch does not take them back.
        let mut moved = with_pins(&["a", "b", "c"]);
        assert!(apply_all(&mut moved, &changes, None));
        assert_eq!(moved.dock.pins, pins(&["a", "b", "c"]));

        // One that cannot be made (a place in a list that is gone) takes the rest with it.
        let mut left = with_pins(&["a"]);
        let held = left.clone();
        let broken = [change("dock.size", serde_json::json!(60)), change("hub.modules.9", serde_json::json!("sound"))];
        assert!(!apply_all(&mut left, &broken, None));
        assert_eq!(left, held);
    }

    #[test]
    fn a_batch_that_names_the_pins_and_the_sign_in_list_as_they_were_judged_does_not_put_them_back_over_what_came_since() {
        // The trial saw the pins [a, b] and the sign-in list off, and let the batch through because it changed neither. By the time
        // the batch is made, `pin_app` has added c and the person has switched the sign-in list on: neither is taken back.
        let mut now = with_pins(&["a", "b", "c"]);
        now.general.start_at_login = true;
        let changes = [
            change("dock.pins", serde_json::json!(["a", "b"])),
            change("general.startAtLogin", serde_json::json!(false)),
            change("dock.size", serde_json::json!(60)),
        ];
        assert!(apply_all(&mut now, &changes, None));
        assert_eq!((now.dock.pins.clone(), now.general.start_at_login, now.dock.size), (pins(&["a", "b", "c"]), true, 60));
    }

    #[test]
    fn an_app_the_dock_knows_may_be_pinned_where_it_is_dropped() {
        let list = pins(&["a", "b", "c"]);
        // Running, listed, and already pinned each make an app known.
        assert_eq!(pins_after_move(&list, "z", Some("b"), true, false), Ok(Some(pins(&["a", "z", "b", "c"]))));
        assert_eq!(pins_after_move(&list, "z", None, false, true), Ok(Some(pins(&["a", "b", "c", "z"]))));
        assert_eq!(pins_after_move(&list, "c", Some("a"), false, false), Ok(Some(pins(&["c", "a", "b"]))));
        assert_eq!(pins_after_move(&[], "z", None, true, false), Ok(Some(pins(&["z"]))));
    }

    #[test]
    fn a_move_that_changes_nothing_is_not_a_change() {
        let list = pins(&["a", "b", "c"]);
        assert_eq!(pins_after_move(&list, "c", None, false, false), Ok(None));
        assert_eq!(pins_after_move(&list, "b", Some("b"), false, false), Ok(None));
    }

    #[test]
    fn an_app_nobody_knows_cannot_be_pinned_or_moved() {
        let list = pins(&["a", "b"]);
        assert!(pins_after_move(&list, "z", None, false, false).is_err());
        assert!(pins_after_move(&list, r"C:\Windows\System32\cmd.exe", Some("a"), false, false).is_err());
        assert!(pins_after_move(&[], "z", None, false, false).is_err());
    }

    #[test]
    fn the_docks_own_items_and_empty_ids_cannot_be_pinned_or_moved() {
        let list = pins(&["a"]);
        for id in ["", "files", "grid", "downloads", "bin", "sep-1", "Microsoft.Windows.Explorer"] {
            // Even when the dock "knows" them in every way there is.
            assert!(pins_after_move(&list, id, None, true, true).is_err(), "{id:?}");
            assert!(pins_after_move(&list, id, Some("a"), true, true).is_err(), "{id:?}");
        }
    }

    #[test]
    fn the_pin_limit_stops_a_pin_and_never_a_move() {
        let many: Vec<String> = (0..settings::MAX_PINS).map(|n| format!("app{n}")).collect();
        assert!(pins_after_move(&many, "new", None, true, true).is_err(), "one more than the limit");
        let moved = pins_after_move(&many, "app0", None, false, false).unwrap().unwrap();
        assert_eq!(moved.len(), settings::MAX_PINS);
        assert_eq!(moved.last().map(String::as_str), Some("app0"));
    }

    #[test]
    fn a_pin_is_taken_away_whatever_it_is() {
        let list = pins(&["a", "b", "gone", "c"]);
        assert_eq!(pins_after_unpin(&list, "gone"), Some(pins(&["a", "b", "c"])));
        assert_eq!(pins_after_unpin(&list, "a"), Some(pins(&["b", "gone", "c"])));
        // Even the ids that cannot be pinned.
        assert_eq!(pins_after_unpin(&pins(&["bin", "a"]), "bin"), Some(pins(&["a"])));
        assert_eq!(pins_after_unpin(&pins(&["", "a"]), ""), Some(pins(&["a"])));
    }

    #[test]
    fn unpinning_what_is_not_pinned_changes_nothing() {
        assert_eq!(pins_after_unpin(&pins(&["a", "b"]), "z"), None);
        assert_eq!(pins_after_unpin(&[], "z"), None);
        assert_eq!(pins_after_unpin(&pins(&["a"]), ""), None);
    }

    // Hide Others -------------------------------------------------------------------------------

    #[test]
    fn hiding_others_minimises_every_window_of_the_other_apps_that_is_not_minimised() {
        let snapshot = desktop(Some(100));
        assert_eq!(others_to_hide(&snapshot.apps, Some("a")), vec![200]);
        assert_eq!(others_to_hide(&snapshot.apps, Some("b")), vec![100], "101 is minimised already");
    }

    #[test]
    fn with_nothing_in_front_nothing_is_hidden() {
        let snapshot = desktop(None);
        assert!(others_to_hide(&snapshot.apps, None).is_empty());
    }

    #[test]
    fn an_app_that_is_not_running_keeps_nothing_and_so_hides_nothing() {
        let snapshot = desktop(Some(100));
        assert!(others_to_hide(&snapshot.apps, Some("quit-a-moment-ago")).is_empty());
        assert!(others_to_hide(&snapshot.apps, Some("")).is_empty());
        assert!(others_to_hide(&[], Some("a")).is_empty());
    }

    #[test]
    fn the_bar_may_send_no_id_to_hide_others() {
        // What the bar sends on the desktop, and what it sends otherwise, both read as the command's argument.
        let none: Option<String> = serde_json::from_value(serde_json::json!(null)).unwrap();
        assert_eq!(none, None);
        let some: Option<String> = serde_json::from_value(serde_json::json!("a")).unwrap();
        assert_eq!(some.as_deref(), Some("a"));
    }

    // Force Quit --------------------------------------------------------------------------------

    fn words(title: &str, question: &str, shared: &str) -> ForceWords {
        ForceWords { title: title.into(), question: question.into(), shared: shared.into() }
    }

    #[test]
    fn force_quit_cannot_ask_without_words() {
        assert!(words("Force Quit", "Force X to quit?", "This also ends: {others}.").check().is_ok());
        assert!(words("", "Force X to quit?", "This also ends: {others}.").check().is_err());
        assert!(words("Force Quit", "", "This also ends: {others}.").check().is_err());
        assert!(words("Force Quit", "Force X to quit?", "").check().is_err());
        assert!(words("  ", "\n", "\t").check().is_err());
    }

    #[test]
    fn words_that_show_nothing_are_no_words() {
        // Zeros are cut out of the text, so text of nothing else is empty by the time it is shown.
        for nothing in ["\0", "\0\0\0", " \0 ", "\u{200B}", "\u{FEFF}\u{200D}", "\u{202E}", "\u{7}\u{1b}", "\u{2060} \n"] {
            assert!(is_blank(nothing), "{nothing:?}");
            assert!(words("T", nothing, "S {others}").check().is_err(), "{nothing:?}");
            assert!(words(nothing, "Q", "S {others}").check().is_err(), "{nothing:?}");
            assert!(words("T", "Q", nothing).check().is_err(), "{nothing:?}");
        }
        for something in ["a", " a ", "\0a", "\u{e9}", "\u{200B}x", "1", "\u{65e5}\u{672c}", "\u{627}"] {
            assert!(!is_blank(something), "{something:?}");
        }
    }

    #[test]
    fn a_text_with_no_letter_or_digit_in_it_is_blank_whatever_it_is_made_of() {
        // Characters that draw nothing or nothing to read, which no list of invisible ones is sure to hold.
        for nothing in [
            "\u{115F}",
            "\u{1160}",
            "\u{3164}",
            "\u{FFA0}",
            "\u{115F}\u{1160}\u{3164}\u{FFA0}",
            " \u{3164} ",
            "\u{2800}",
            "\u{180E}",
            "\u{E0020}",
            "\u{FE0F}",
            "\u{034F}",
            "\u{2063}\u{2064}",
            "\u{2026}",
            "...",
            "?!",
            "\u{1F600}",
            "\u{25A0}",
            "-",
            "",
        ] {
            assert!(is_blank(nothing), "{nothing:?}");
            assert!(words("T", "Q", nothing).check().is_err(), "{nothing:?}");
        }
        // A letter among them is enough, whatever else is there.
        for something in ["\u{3164}a", "a\u{FFA0}", "\u{2026}1", "\u{1F600} ok", "\u{4e2d}"] {
            assert!(!is_blank(something), "{something:?}");
        }
    }

    #[test]
    fn the_words_are_judged_as_they_will_be_shown_cut_to_size() {
        let past_the_cut = |size: usize| format!("{}x", "\u{2026}".repeat(size));
        // The only letter lies past the cut: nothing that a person can read is shown.
        assert!(words(&past_the_cut(MOST_TITLE), "Q", "S {others}").check().is_err());
        assert!(words("T", &past_the_cut(MOST_QUESTION), "S {others}").check().is_err());
        assert!(words("T", "Q", &past_the_cut(MOST_SHARED)).check().is_err());
        // One place earlier it is shown.
        assert!(words(&past_the_cut(MOST_TITLE - 1), "Q", "S {others}").check().is_ok());
        assert!(words("T", &past_the_cut(MOST_QUESTION - 1), "S {others}").check().is_ok());
        assert!(words("T", "Q", &past_the_cut(MOST_SHARED - 1)).check().is_ok());
        // Zeros are cut out before the count: a zero between the marks and the letter moves nothing.
        assert!(words("T", &format!("{}\0x", "\u{2026}".repeat(MOST_QUESTION - 1)), "S").check().is_ok());
    }

    #[test]
    fn the_words_come_as_the_page_sends_them() {
        let sent = serde_json::json!({ "title": "T", "question": "Q", "shared": "S {others}" });
        let parsed: ForceWords = serde_json::from_value(sent).unwrap();
        assert_eq!((parsed.title.as_str(), parsed.question.as_str(), parsed.shared.as_str()), ("T", "Q", "S {others}"));
        let missing = serde_json::json!({ "title": "T", "question": "Q" });
        assert!(serde_json::from_value::<ForceWords>(missing).is_err(), "all three are needed");
    }

    #[test]
    fn the_question_alone_when_no_other_app_goes_down_with_the_first() {
        let (title, question) = question_text(&words("Force Quit", "Force Notes to quit?", "This also ends: {others}."), "Notes", &[]);
        assert_eq!(title, "Force Quit");
        assert_eq!(question, "Force Notes to quit?");
    }

    #[test]
    fn the_app_is_named_when_the_page_did_not() {
        let plain = words("Force Quit", "Are you sure?", "This also ends: {others}.");
        let (_, question) = question_text(&plain, "Notes", &[]);
        assert_eq!(question, "Are you sure?\n\nNotes");
        let (_, question) = question_text(&plain, "Notes", &["Y".to_owned()]);
        assert_eq!(question, "Are you sure?\n\nNotes\n\nThis also ends: Y.");
        // However the page wrote it, a name it does not hold is added, and one it holds is not repeated.
        assert_eq!(question_text(&words("T", "Force NOTES to quit?", "{others}"), "Notes", &[]).1, "Force NOTES to quit?");
        // A name that cannot be shown adds nothing; a long one is cut.
        assert_eq!(question_text(&plain, "\0 \0", &[]).1, "Are you sure?");
        assert_eq!(question_text(&plain, &"n".repeat(500), &[]).1.chars().count(), "Are you sure?".chars().count() + 2 + 60);
    }

    #[test]
    fn the_other_apps_are_named_when_they_go_down_too() {
        let also = vec!["Y".to_owned(), "Z".to_owned()];
        let (_, question) = question_text(&words("Force Quit", "Force Notes to quit?", "This also ends: {others}."), "Notes", &also);
        assert_eq!(question, "Force Notes to quit?\n\nThis also ends: Y, Z.");
    }

    #[test]
    fn the_words_are_cut_to_a_size_a_window_can_hold() {
        let long = "x".repeat(5000);
        let (title, question) = question_text(&words(&long, &long, &long), "x", &["Y".to_owned()]);
        assert_eq!(title.chars().count(), 80);
        // The question, the break, and the sentence: each cut to 300 before they are joined.
        assert!(question.chars().count() <= 300 + 2 + 1 + 2 + 300, "{}", question.chars().count());
        let many: Vec<String> = (0..50).map(|n| format!("{n}{}", "n".repeat(500))).collect();
        let (_, question) = question_text(&words("T", "Q", "{others}"), "Q", &many);
        assert!(question.chars().count() < 1000, "{}", question.chars().count());
    }

    #[test]
    fn a_long_list_of_names_is_cut_after_a_few_and_says_so() {
        let names: Vec<String> = (0..12).map(|n| n.to_string()).collect();
        assert_eq!(names_list(&names), "0, 1, 2, 3, 4, 5, 6, 7, …");
        assert_eq!(names_list(&names[..8]), "0, 1, 2, 3, 4, 5, 6, 7");
        assert_eq!(names_list(&[]), "");
    }

    #[test]
    fn a_name_is_found_in_the_question_only_as_a_word_of_its_own() {
        // As a word, in any letter case, next to marks.
        for question in ["Force Notes to quit?", "force NOTES to quit?", "Notes", "Quit Notes.", "Quit \"Notes\"?", "(Notes)", "Notes: quit?"] {
            assert!(names_app(question, "Notes"), "{question:?}");
        }
        // Inside other words, or with letters or digits against it, it is not named.
        for question in ["Force Notepad to quit?", "Force Footnotes to quit?", "Force Notes2 to quit?", "Notesy", "UnNotes", "Force 2Notes", "Force Notes\u{e9}", "Are you sure?", ""] {
            assert!(!names_app(question, "Notes"), "{question:?}");
        }
        // Found later when the first place is not a word of its own.
        assert!(names_app("Footnotes and Notes", "Notes"));
        assert!(!names_app("Footnotes and Notesy", "Notes"));
    }

    #[test]
    fn a_name_of_fewer_than_four_characters_is_never_taken_as_named() {
        for name in ["X", "Go", "Zip", ""] {
            assert!(!names_app(&format!("Force {name} to quit?"), name), "{name:?}");
        }
        assert!(names_app("Force Word to quit?", "Word"), "four are enough");
        // Characters, not bytes: three letters of several bytes each are still three.
        assert!(!names_app("Force \u{65e5}\u{672c}\u{8a9e} to quit?", "\u{65e5}\u{672c}\u{8a9e}"));
        // So the app is named after the question, which may be about anything.
        let (_, question) = question_text(&words("T", "Do you want to quit X?", "S {others}"), "X", &[]);
        assert_eq!(question, "Do you want to quit X?\n\nX");
        let (_, question) = question_text(&words("T", "Force Notepad to quit?", "S {others}"), "Notes", &[]);
        assert_eq!(question, "Force Notepad to quit?\n\nNotes", "a short name inside another word is no naming");
    }

    #[test]
    fn names_with_capitals_outside_ascii_and_odd_lengths_are_found_without_cutting_a_letter() {
        assert!(names_app("Quit \u{c9}COLE now?", "\u{e9}cole"));
        assert!(!names_app("Quit \u{c9}COLES now?", "\u{e9}cole"));
        // Letters whose lower case is longer than they are.
        assert!(names_app("Quit \u{130}stanbul now?", "\u{130}stanbul"));
        for text in ["\u{1f600}", "\u{130}\u{130}\u{130}\u{130}", "\u{202e}Notes\u{202c}"] {
            let _ = names_app(text, "Notes");
            let _ = names_app("Notes", text);
        }
    }

    #[test]
    fn only_the_first_others_is_put_in_and_the_sentence_is_cut_to_size() {
        let also = vec!["Y".to_owned(), "Z".to_owned()];
        let twice = words("T", "Force Notes to quit?", "Also {others} and {others}.");
        let (_, question) = question_text(&twice, "Notes", &also);
        assert_eq!(question, "Force Notes to quit?\n\nAlso Y, Z and {others}.");
        // The names are at the end of a text that is cut: the sentence stays within its size.
        let names: Vec<String> = (0..8).map(|n| format!("{n}{}", "n".repeat(100))).collect();
        let long_list = words("T", "Force Notes to quit?", &format!("{}{{others}}", "s".repeat(250)));
        let (_, question) = question_text(&long_list, "Notes", &names);
        let sentence = question.split("\n\n").last().unwrap_or("");
        assert_eq!(sentence.chars().count(), MOST_SENTENCE, "250 letters and the names would be longer; it is cut");
        assert!(!sentence.contains("{others}"));
    }

    #[test]
    fn a_zero_in_the_words_would_cut_the_text_short_so_it_is_left_out() {
        assert_eq!(clip("a\0b", 10), "ab");
        assert_eq!(clip("héllo wörld", 5), "héllo", "characters, not bytes");
    }

    #[test]
    fn after_the_answer_a_process_that_was_asked_about_and_still_stands_is_ended() {
        let asked = control::Plan { end: vec![7], close: vec![] };
        let now = [(10, Behind::Program(7)), (11, Behind::Program(7))];
        assert_eq!(after_answer(&asked, &now), (vec![7], vec![]));
    }

    #[test]
    fn after_the_answer_a_window_that_is_gone_ends_nothing_of_its_process() {
        let asked = control::Plan { end: vec![7], close: vec![] };
        // The window went away while the question was open: Windows has no process for it any more.
        assert_eq!(after_answer(&asked, &[(10, Behind::Unknown)]), (vec![], vec![10]));
        assert_eq!(after_answer(&asked, &[]), (vec![], vec![]));
    }

    #[test]
    fn after_the_answer_a_process_that_was_not_asked_about_is_not_ended_but_its_window_is_asked_to_close() {
        let asked = control::Plan { end: vec![7], close: vec![] };
        let now = [(10, Behind::Program(8)), (11, Behind::Program(7))];
        assert_eq!(after_answer(&asked, &now), (vec![7], vec![10]));
    }

    #[test]
    fn after_the_answer_what_may_not_be_ended_is_only_asked_to_close() {
        let asked = control::Plan { end: vec![7], close: vec![12] };
        let now = [(10, Behind::Program(7)), (12, Behind::Protected), (13, Behind::Ours), (14, Behind::Unknown)];
        assert_eq!(after_answer(&asked, &now), (vec![7], vec![12, 14]));
        // A process that has turned protected since the question is not ended at all.
        assert_eq!(after_answer(&asked, &[(10, Behind::Protected)]), (vec![], vec![10]));
    }

    #[test]
    fn the_windows_of_a_process_that_could_not_be_ended_are_found() {
        let now = [(10, Behind::Program(7)), (11, Behind::Program(8)), (12, Behind::Program(7)), (13, Behind::Protected)];
        assert_eq!(windows_behind(&now, 7), vec![10, 12]);
        assert_eq!(windows_behind(&now, 9), Vec::<isize>::new());
    }

    #[test]
    fn only_one_question_is_open_at_a_time() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let first = Asking::begin(&FLAG);
        assert!(first.is_some());
        assert!(Asking::begin(&FLAG).is_none(), "a second one while the first is open");
        // The refused one must not have given the right away: the question is still open.
        assert!(FLAG.load(Ordering::Acquire), "a refused attempt left the flag as it was");
        assert!(Asking::begin(&FLAG).is_none(), "a third one while the first is still open");
        drop(first);
        assert!(!FLAG.load(Ordering::Acquire));
        assert!(Asking::begin(&FLAG).is_some(), "after the first has ended");
    }

    // Starts under way ----------------------------------------------------------------------------------

    /// A set of starts of its own, with the number of places the real one has, that lives for the rest of
    /// the test run, as the real one does.
    fn starts_of_its_own() -> &'static Slots {
        Box::leak(Box::new(Slots::new("test starts", MOST_STARTS)))
    }

    #[test]
    fn a_start_of_an_app_that_is_still_under_way_is_refused() {
        let starts = starts_of_its_own();
        let first = starts.take("a").expect("room");
        assert_eq!(starts.take("a").err(), Some(Refused::Same));
        // The refused one gave nothing away: the first still holds its place.
        assert_eq!(starts.under_way(), 1);
        assert_eq!(starts.take("a").err(), Some(Refused::Same));
        drop(first);
        assert_eq!(starts.under_way(), 0);
        assert!(starts.take("a").is_ok(), "after the first has come back");
    }

    #[test]
    fn no_more_than_four_starts_are_under_way_and_a_place_given_back_is_used_again() {
        assert_eq!(MOST_STARTS, 4);
        let starts = starts_of_its_own();
        let held: Vec<Held> = (0..MOST_STARTS).map(|n| starts.take(&format!("app {n}")).expect("room")).collect();
        assert_eq!(starts.under_way(), MOST_STARTS);
        assert_eq!(starts.take("one more").err(), Some(Refused::Full));
        assert_eq!(starts.under_way(), MOST_STARTS, "a start that was dropped holds nothing");
        assert_eq!(starts.dropped(), 1);
        drop(held);
        assert_eq!(starts.under_way(), 0);
        assert!(starts.take("one more").is_ok());
    }

    #[test]
    fn a_place_among_the_starts_is_given_back_when_the_thread_could_not_be_started_or_panics() {
        let starts = starts_of_its_own();
        // What a thread that cannot be started does with its closure: drops it, unrun.
        let place = starts.take("a").expect("room");
        let work = move || {
            let _place = place;
        };
        assert_eq!(starts.under_way(), 1);
        drop(work);
        assert_eq!(starts.under_way(), 0);
        // A thread that panics drops what it holds on the way out.
        let place = starts.take("b").expect("room");
        let ended = thread::spawn(move || {
            let _place = place;
            panic!("the start failed");
        })
        .join();
        assert!(ended.is_err());
        assert_eq!(starts.under_way(), 0);
    }

    #[test]
    fn of_many_starts_at_once_on_many_threads_exactly_the_most_are_let_in() {
        let starts = starts_of_its_own();
        let gate = Arc::new(std::sync::Barrier::new(16));
        let threads: Vec<_> = (0..16)
            .map(|n| {
                let gate = gate.clone();
                thread::spawn(move || {
                    gate.wait();
                    starts.take(&format!("app {n}"))
                })
            })
            .collect();
        let results: Vec<_> = threads.into_iter().map(|t| t.join().unwrap()).collect();
        let let_in = results.iter().filter(|r| r.is_ok()).count();
        assert_eq!(let_in, MOST_STARTS);
        assert!(results.iter().filter_map(|r| r.as_ref().err()).all(|why| *why == Refused::Full));
        assert_eq!(starts.under_way(), MOST_STARTS);
    }

    #[test]
    fn a_start_that_never_comes_back_is_given_up_and_does_not_refuse_every_later_one() {
        // The case of the report: four calls that hang held every place for the life of the program.
        let starts = starts_of_its_own();
        let began = std::time::Instant::now();
        let patience = Duration::from_secs(180);
        let stuck: Vec<Held> = (0..MOST_STARTS).map(|n| starts.take_at(&format!("app {n}"), began, patience).expect("room")).collect();
        assert_eq!(starts.take_at("later", began + Duration::from_secs(179), patience).err(), Some(Refused::Full));
        // Past the patience the places are given up: a start of another app, and of the same app, is let in.
        let after = began + Duration::from_secs(181);
        let again = starts.take_at("app 0", after, patience).expect("the first call's place was given up");
        let other = starts.take_at("later", after, patience).expect("room");
        assert_eq!(starts.abandoned(), MOST_STARTS as u64);
        // The old calls coming back late give their own places back, not the places of the new starts.
        drop(stuck);
        assert_eq!(starts.under_way(), 2);
        drop((again, other));
        assert_eq!(starts.under_way(), 0);
    }

    #[test]
    fn the_counts_of_the_starts_have_the_four_numbers_of_the_report() {
        let counts = starts();
        assert_eq!(counts.failed, STARTS_FAILED.load(Ordering::Relaxed));
        assert_eq!(counts.under_way, STARTS.under_way());
    }

    #[test]
    fn what_the_dock_is_told_of_a_start_that_failed_has_an_id_and_a_name() {
        let json = serde_json::to_value(StartFailed { id: "app".into(), name: "Notes".into(), files: true }).unwrap();
        assert_eq!(json, serde_json::json!({ "id": "app", "name": "Notes", "files": true }));
    }

    // Opening and finding -------------------------------------------------------------------------------

    #[test]
    fn a_job_that_found_no_place_is_no_error_for_the_same_item_and_an_error_when_there_are_too_many() {
        assert_eq!(after_refusal(Refused::Same), Ok(()));
        assert_eq!(after_refusal(Refused::Full), Err("too many things are being opened".to_owned()));
    }

    #[test]
    fn the_docks_own_items_have_a_target_and_a_name_and_nothing_else_has() {
        for (id, target) in [("files", "explorer.exe"), ("downloads", "shell:Downloads"), ("bin", "shell:RecycleBinFolder")] {
            assert_eq!(item_target(id), Some(target));
        }
        for id in ["grid", "", "Files", "explorer.exe", "../files", "bin "] {
            assert_eq!(item_target(id), None, "{id:?}");
        }
    }

    // The dock's pins are never a `set_setting`'s -------------------------------------------------------

    #[test]
    fn a_setting_applied_on_the_current_settings_leaves_the_pins_as_they_were_just_before() {
        let mut current = with_pins(&["a", "b"]);
        // The pre-check ran on a copy with other pins; the settings are what a `pin_app` made them since.
        assert!(apply_keeping_pins(&mut current, "dock.size", serde_json::json!(64)).is_ok());
        assert_eq!(current.dock.pins, pins(&["a", "b"]));
        assert_eq!(current.dock.size, 64);
        // Whatever the path does to them, they are put back.
        let _ = apply_keeping_pins(&mut current, "dock.pins", serde_json::json!(["x", "y", "z"]));
        assert_eq!(current.dock.pins, pins(&["a", "b"]));
        // An error changes nothing and says why.
        assert!(apply_keeping_pins(&mut current, "dock.nothing", serde_json::json!(1)).is_err());
        assert_eq!(current.dock.pins, pins(&["a", "b"]));
    }

    #[test]
    fn the_right_to_ask_comes_back_when_the_thread_could_not_be_started() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let asking = Asking::begin(&FLAG).expect("free");
        // What a thread that cannot be started does with its closure: drops it, unrun.
        let work = move || {
            let _asking = asking;
        };
        assert!(FLAG.load(Ordering::SeqCst));
        drop(work);
        assert!(!FLAG.load(Ordering::SeqCst), "the closure's end gave it back");
    }

    #[test]
    fn the_right_to_ask_comes_back_when_the_work_ends() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let asking = Asking::begin(&FLAG).expect("free");
        thread::spawn(move || {
            let _asking = asking;
        })
        .join()
        .unwrap();
        assert!(!FLAG.load(Ordering::SeqCst));
    }

    #[test]
    fn the_right_to_ask_comes_back_when_the_work_panics() {
        static FLAG: AtomicBool = AtomicBool::new(false);
        let asking = Asking::begin(&FLAG).expect("free");
        let ended = thread::spawn(move || {
            let _asking = asking;
            panic!("the work failed");
        })
        .join();
        assert!(ended.is_err());
        assert!(!FLAG.load(Ordering::SeqCst));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_development_hook_answers_yes_or_no_and_nothing_else() {
        assert_eq!(hook_answer("yes"), Some(true));
        assert_eq!(hook_answer("OK"), Some(true));
        assert_eq!(hook_answer(" no "), Some(false));
        assert_eq!(hook_answer("cancel"), Some(false));
        assert_eq!(hook_answer(""), None);
        assert_eq!(hook_answer("maybe"), None);
    }
}
