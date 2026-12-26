//! WowOS: a menu bar, dock and launcher for Windows.

// No console window in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app_grid;
mod bars;
mod commands;
mod desk;
mod drops;
mod dry;
mod engine;
mod finder;
mod glass;
mod goodbye;
mod icons;
mod logging;
mod newest;
mod opener;
mod options;
mod overlays;
mod overview;
mod panels;
mod peek;
mod pictures;
mod pointer;
mod previews;
mod quick;
mod saver;
mod screens;
mod settings_file;
mod shell;
mod slots;
mod store;
mod switcher;
mod trial;
mod used;
mod wallpapers;
mod watchdog;
mod welcome;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::model::RadioState;
use wowos_shell::taskbar::{self, Whose};
use wowos_shell::{autostart, instance, settings, surface, util};
use percent_encoding::percent_decode_str;
use tauri::http::{HeaderValue, Response, StatusCode, header};
use tauri::ipc::Invoke;
use tauri::{AppHandle, Manager, RunEvent, Url, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use windows::Win32::UI::WindowsAndMessaging::{
    IDOK, IDYES, MB_ICONQUESTION, MB_ICONWARNING, MB_OK, MB_SETFOREGROUND, MB_TOPMOST, MB_YESNO, MESSAGEBOX_RESULT, MESSAGEBOX_STYLE, MessageBoxW,
};
use windows::core::{HSTRING, w};

use crate::options::{Errand, Mode, Options};
use crate::screens::{bar_label, seat_of};
use crate::store::{Shared, lock};

/// Passed to the browser engine for every surface. All surfaces must use the same arguments to
/// share one engine.
///
/// The first line is what the toolkit passes by default. The second makes pages from the same site
/// share a process, which is most of the memory saved. With the third a film that is looked at in Quick
/// Preview begins to play, although nobody has clicked in the page. The rest keeps the engine off the
/// network. Every page and picture comes from this program, yet the engine asks Microsoft for its own
/// configuration at every start, and looks for a proxy. The last line knows no name but this computer's
/// own, whatever a later version of the engine may want to ask, and wherever.
///
/// It holds for all that the engine asks through its own network service, and one part goes past that. A
/// library for accounts looks up who is signed in to Windows and fetches their profile from Microsoft, some
/// seconds after the second start with the same data folder and every one after it (seen with version 159).
/// With the two features on `WAM` (Windows' keeper of accounts) off, it finds no account and asks nobody.
/// They must both be off. There may be only one `--disable-features`: of two the engine heeds the last.
const BROWSER_ARGS: &str = concat!(
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection,msOneAuthWAM,msForceOneAuthWAM",
    " --process-per-site",
    " --autoplay-policy=no-user-gesture-required",
    " --disable-background-networking --disable-component-update --no-proxy-server",
    " --host-resolver-rules=\"MAP * ~NOTFOUND , EXCLUDE localhost , EXCLUDE *.localhost , EXCLUDE 127.0.0.1\"",
);

/// The arguments for this run. Development builds can open the engine's debugging port, on this
/// computer only, so that tests can drive the surfaces; release builds never do.
pub(crate) fn browser_args() -> String {
    #[cfg(debug_assertions)]
    if let Some(port) = std::env::var("WOWOS_DEVTOOLS_PORT").ok().and_then(|p| p.parse::<u16>().ok()) {
        return format!("{BROWSER_ARGS} --remote-debugging-port={port}");
    }
    BROWSER_ARGS.to_owned()
}

fn core(app: &AppHandle) -> Option<Arc<Shared>> {
    app.try_state::<Arc<Shared>>().map(|state| state.inner().clone())
}

/// The address of a surface's page. The bars share one page, which is told the number of its display (its seat).
fn address(label: &str) -> String {
    match seat_of(label) {
        Some(seat) if seat > 0 => format!("index.html?surface=bar&seat={seat}"),
        _ => format!("index.html?surface={label}"),
    }
}

/// Waits until the window of this name that was just given up is gone, for a second at most: until then there cannot be
/// another of the same name. Not for the main thread, which is what the window goes on.
pub(crate) fn wait_until_gone(app: &AppHandle, label: &str) {
    for _ in 0..20 {
        if app.get_webview_window(label).is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(50));
    }
}

/// How large a surface's window is until it is put in its place, in CSS pixels. Small on purpose. Measured, by turns and with
/// nothing else changed: with 480 by 120 all of WowOS took 264 MB at rest, with this 231. The difference is in the engine's
/// graphics process, whose driver keeps what it reserved while the pages started. No page counts on this size: the bar and the
/// dock are placed before they are shown, and the panels and Search say how large they want to be.
const FIRST_SIZE: (f64, f64) = (32.0, 16.0);

/// Creates one surface's window, hidden, and gives it the shell's window styles.
pub(crate) fn create_surface(app: &AppHandle, label: &str, takes_focus: bool) -> tauri::Result<isize> {
    let window = engine::given(WebviewWindowBuilder::new(app, label, WebviewUrl::App(address(label).into())))
        .title(format!("WowOS {label}"))
        .inner_size(FIRST_SIZE.0, FIRST_SIZE.1)
        .transparent(true)
        .decorations(false)
        .shadow(false)
        .skip_taskbar(true)
        .always_on_top(true)
        .resizable(false)
        .visible(false)
        .focused(false)
        .focusable(takes_focus)
        // Nothing dragged from another program is taken by the toolkit's own two handlers, which would show
        // "copy" over every surface and hand the paths of the files to the page. The engine's own is
        // switched off in engine.rs. What the dock takes is in drops.rs.
        .disable_drag_drop_handler()
        .drag_and_drop(false)
        .build()?;
    // From here on the engine's failures are noticed, whatever surface this is (see engine.rs).
    engine::watch(&window);
    let native = window.hwnd()?;
    surface::adopt(native, takes_focus);
    // The last step has to be taken by the thread the window belongs to, which is not always
    // the one we are on: overlays are made from a worker.
    let id = util::hwnd_id(native);
    let name = label.to_owned();
    window.run_on_main_thread(move || {
        if !surface::unframe(util::hwnd(id)) {
            log::warn!("{name}: Windows may paint a title strip on this surface");
        }
    })?;
    Ok(id)
}

/// Creates the three surfaces that exist from the start. The error is a sentence for the log and
/// for the person: which surface, and what the web engine said.
fn create_surfaces(app: &AppHandle, shared: &Shared) -> Result<(), String> {
    // Test hook, development builds only: behave as if the first surface could not be made.
    if watchdog::debug_fail_setup() {
        return Err("debug hook WOWOS_FAIL=setup: the bar surface could not be created".into());
    }
    let made = |label: &str, takes_focus: bool| {
        create_surface(app, label, takes_focus).map_err(|error| format!("the {label} surface could not be created: {error}"))
    };
    shared.windows.bar.set(made("bar", false)?);
    shared.windows.dock.set(made("dock", false)?);
    shared.windows.panel.set(made("panel", true)?);
    Ok(())
}

fn picture(mime: &str, cache: &str, bytes: Vec<u8>) -> Response<Vec<u8>> {
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(header::CACHE_CONTROL, cache)
        .header(header::ACCESS_CONTROL_ALLOW_ORIGIN, "*")
        .body(bytes)
        .unwrap_or_default()
}

/// The program's commands, for its own pages only. The toolkit would also do what the frame in Quick Preview asks for, because the address of
/// that is one of the program's too, and what is in it came with a file that anyone may have made.
fn for_our_pages(commands: impl Fn(Invoke) -> bool + Send + Sync + 'static) -> impl Fn(Invoke) -> bool + Send + Sync + 'static {
    move |invoke| {
        let webview = invoke.message.webview_ref();
        if is_from_elsewhere(invoke.message.headers().get(header::ORIGIN), webview.url().ok().as_ref()) {
            log::warn!("{}: something other than its page has asked for a command", webview.label());
            invoke.resolver.reject("only the page of this window may ask for it");
            return true;
        }
        commands(invoke)
    }
}

/// Whether a call was made by another site than the one that the window's page is from. The toolkit's second way does not say who calls, but
/// only the page itself has it.
fn is_from_elsewhere(origin: Option<&HeaderValue>, page: Option<&Url>) -> bool {
    origin.is_some_and(|origin| page.is_none_or(|page| origin.as_bytes() != page.origin().ascii_serialization().as_bytes()))
}

fn missing() -> Response<Vec<u8>> {
    let mut response = Response::new(Vec::new());
    *response.status_mut() = StatusCode::NOT_FOUND;
    response
}

/// Where each surface is and how it is styled.
fn surfaces(shared: &Shared) -> Vec<commands::SurfaceReport> {
    let first = [
        ("bar", shared.windows.bar.get()),
        ("dock", shared.windows.dock.get()),
        ("panel", shared.windows.panel.get()),
        ("search", shared.overlays.window("search")),
        ("grid", shared.overlays.window("grid")),
        (overview::LABEL, shared.overlays.window(overview::LABEL)),
        (previews::LABEL, shared.previews.window()),
        (switcher::LABEL, shared.switcher.window()),
        (quick::LABEL, shared.quick.window()),
        ("settings", shared.app.get_webview_window("settings").and_then(|window| window.hwnd().ok())),
    ];
    let further = shared.bars.standing().into_iter().map(|bar| (bar_label(bar.seat), Some(bar.window)));
    first
        .into_iter()
        .map(|(label, window)| (label.to_owned(), window))
        .chain(further)
        .filter_map(|(label, window)| {
            let window = window?;
            let (style, ex_style) = surface::styles(window);
            Some(commands::SurfaceReport {
                label,
                rect: surface::bounds(window),
                visible: surface::is_visible(window),
                adopted: surface::is_adopted(window),
                click_through: surface::is_click_through(window),
                foreground: surface::is_foreground(window),
                style,
                ex_style,
            })
        })
        .collect()
}

/// The lines `--report` prints: the surfaces and a summary of the state. For automated checks, and
/// for the development build's `debug_report` command, which answers with the same lines.
fn report_lines(shared: &Shared) -> Vec<String> {
    let mut lines = Vec::new();
    let dog = watchdog::status();
    let looked = shell::looked();
    for s in surfaces(shared) {
        // For the two surfaces the takeover waits for: has the page reported in, and has the
        // first look been taken. Appended, so that the fields before it stay where they were.
        let gate = match s.label.as_str() {
            "bar" => format!(" loaded={} looked={looked}", dog.bar),
            "dock" => format!(" loaded={} looked={looked}", dog.dock),
            _ => String::new(),
        };
        // Appended last, as the gate's are: whether the engine's failures are being listened for on
        // this surface, and how often its page has been reloaded after one.
        let watch = engine::surface_suffix(&s.label);
        lines.push(format!(
            "surface {} rect={:?} visible={} adopted={} through={} style={:#010x} ex={:#010x}{gate}{watch}",
            s.label, s.rect, s.visible, s.adopted, s.click_through, s.style, s.ex_style
        ));
    }
    // Every surface that has ever been watched, Settings included, and the engine's browser
    // process, which is the one to find when a test ends a process of the engine.
    lines.push(engine::summary_line());
    for s in engine::stats() {
        lines.push(format!(
            "engine-surface {} watch={} failures={} reloads={} browser-pid={}",
            s.label,
            s.watching,
            s.failures,
            s.reloads,
            s.browser_pid.map_or("none".to_owned(), |pid| pid.to_string()),
        ));
    }
    lines.push(format!(
        "gate bar-page={} dock-page={} pages-in={} looked={looked} aside={} desk={} taskbar-hidden={}",
        dog.bar,
        dog.dock,
        watchdog::pages_in(),
        shell::stood_aside(),
        shared.desk.phase().name(),
        shared.desk.report().taskbar == "hidden",
    ));
    lines.push(format!(
        "watchdog phase={} setup-done={} desk-may-start={} ending={} giving-up={} quit-after={} next-ms={} setup-by-s={} pages-by-s={} elapsed-ms={}",
        dog.phase,
        dog.setup_done,
        dog.desk_may_start,
        dog.ending,
        dog.giving_up,
        dog.quit_after.map_or("none".to_owned(), |q| q.as_secs().to_string()),
        dog.next.map_or("none".to_owned(), |n| n.as_millis().to_string()),
        dog.setup_by.as_secs_f64(),
        dog.pages_by.as_secs_f64(),
        dog.elapsed.as_millis(),
    ));
    let keys = shared.desk.report();
    lines.push(format!(
        "keys search={} overview={} app-overview={} win-key={}",
        keys.shortcut, keys.overview_shortcut, keys.app_shortcut, keys.win_key,
    ));
    let state = shared.state();
    let main_display = state.displays.first().cloned().unwrap_or_default();
    let main_bar = state.glass.bars.first().cloned().unwrap_or_default();
    lines.push(format!(
        "state display={}x{}@{} dock-items={} front={:?} bar-glass={:?}/{} dock-glass={:?}/{} theme={:?}",
        main_display.bounds.width,
        main_display.bounds.height,
        main_display.scale,
        state.dock.len(),
        state.front.name,
        main_bar.scheme,
        main_bar.image.is_some(),
        state.glass.dock.scheme,
        state.glass.dock.image.is_some(),
        state.appearance.theme,
    ));
    // The displays, how many of them have a bar, which one has the dock (the main one is 0), and how many an app has to itself.
    let screens = lock(&shared.screens).clone();
    lines.push(format!(
        "displays count={} bars={} dock-on={} covered={} sizes={} dock-edge={:?}",
        screens.all().len(),
        screens.with_bar().len(),
        screens.dock_seat(),
        shell::covered_displays(),
        screens.in_words(),
        state.dock_edge
    ));
    // Appended after the lines above: what the pages can ask the program to do, as it stands now.
    lines.push(format!("acts launching={} force-asking={}", shared.launching_count(), commands::force_asking()));
    // Appended after those: how a change travels. Patches handed to the publisher and messages sent
    // to the pages (fewer when patches were merged), and passes of the dock's rebuild.
    let flow = shared.flow();
    lines.push(format!("state-flow queued={} emitted={} rebuild-passes={}", flow.queued, flow.emitted, shared.rebuild_passes()));
    // The settings file: writes done, whether a change waits to be written, whether the last write failed.
    lines.push(format!("save writes={} pending={} failed={}", flow.writes, flow.pending, flow.failed));
    // The look thread: looks taken, how many it was asked for, and the recycle bin's asking.
    let look = shell::counts();
    lines.push(format!(
        "look passes={} poked={} bin-asks={} bin-last-ms={} bin-pause-s={}",
        look.looks, look.poked, look.bin_asks, look.bin_last_ms, look.bin_pause_s
    ));
    // The glass: the wallpaper decoded for its copies (dear), and strips cut from them (cheap), with the kind, the strengths and the copies.
    lines.push(shared.glass.line(&shared.panes()));
    // Appended after those: the surfaces. How often each repair of an overlay's races was needed.
    let (take_backs, late_hides, stray_hides, begin_hides) = shared.overlays.repair_counts();
    lines.push(format!("overlays take-backs={take_backs} late-hides={late_hides} stray-hides={stray_hides} begin-hides={begin_hides}"));
    // Whether the panel's page has said it is listening, and the shows kept back for it and sent to it.
    let (listening, held_back, resent) = shared.panels.counts();
    lines.push(format!("panel listening={listening} held-back={held_back} resent={resent}"));
    // The previews over the dock: whether their page is listening, how often they were opened, and how often they were
    // brought up to date while they were open.
    let (listening, opened, renewed) = shared.previews.counts();
    lines.push(format!("previews listening={listening} opened={opened} renewed={renewed} open={}", shared.previews.is_open()));
    lines.push(shared.overview.line());
    lines.push(shared.switcher.line());
    lines.push(shared.quick.line());
    lines.push(shared.wallpapers.line());
    // Whether the hub's readings are being taken and how many looks have been taken: one more a second while it shows them, none when it does not.
    lines.push(wowos_shell::load::line());
    // What the Control Hub has switches for on this computer, whether an app can choose the output on this Windows, and what is
    // read of the sound, which is nothing unless the hub shows it. Never a name.
    let (now, _com) = (&state.status, wowos_shell::com::ComGuard::multithreaded());
    let radio = |radio: Option<RadioState>| radio.map_or("none".to_owned(), |state| format!("{state:?}").to_lowercase());
    lines.push(format!(
        "hub wifi={} bluetooth={} awake={} output={} can-choose={} sound={}",
        radio(now.wifi),
        radio(now.bluetooth),
        now.awake,
        now.output.is_some(),
        wowos_shell::sound::can_choose(),
        now.sound.as_ref().map_or("unread".to_owned(), |sound| format!("{}/{}", sound.outputs.len(), sound.apps.len())),
    ));
    // The dock's pointer loop: an icon is held now, releases away from the window told to the page, looks that kept an
    // auto-hiding dock in view only because an icon was held, and how many times a corner of a display was asked for.
    let (held, releases, held_keeps, corners) = shared.pointer.counts();
    // How often a window that nobody sees stood ready for the second click of a double click, and how many clicks it took.
    let (ready, taken) = wowos_shell::second_click::counts();
    lines.push(format!("pointer held={held} releases={releases} held-keeps={held_keeps} corners={corners} second-clicks={taken}/{ready}"));
    // What was dragged onto the dock from other programs: whether it can be, drags that came over it, ones let go there, what
    // was then handed to an app, kept in the dock or put in a folder, drops the page gave no answer for in time, and windows
    // brought forward because something was held over their app.
    let drops = shared.drops.counts();
    lines.push(format!(
        "drops listening={} drags={} let-go={} opened={} kept={} filled={} filling={} unanswered={} raised={}",
        drops.listening,
        drops.drags,
        drops.let_go,
        drops.opened,
        drops.kept,
        drops.filled,
        wowos_shell::drops::filling(),
        drops.unanswered,
        drops.raised
    ));
    // The icons: pictures kept and their weight, helper threads alive, lookups started, ones that overran
    // the limit, and requests answered with a stand-in at once (key slow lately; helpers all busy).
    // Then, at the end: helpers the worker stopped waiting for, the places and keys remembered as slow
    // (stuck, resting, patient), keys owed a better picture, keys told to the pages, lookups that found
    // their place not there at once, and keys that could not be owed for want of room.
    let icons = shared.icons.stats();
    lines.push(format!(
        "icons cached={} bytes={} helpers={} lookups={} overruns={} slow-skips={} busy-skips={} overdue={} scopes={} stuck={} resting={} patient={} owed={} told={} gone={} owed-lost={}",
        icons.cached,
        icons.bytes,
        icons.helpers,
        icons.lookups,
        icons.overruns,
        icons.slow_skips,
        icons.busy_skips,
        icons.overdue,
        icons.scopes,
        icons.stuck,
        icons.resting,
        icons.patient,
        icons.owed,
        icons.told,
        icons.gone,
        icons.owed_lost
    ));
    // Appended after that: starts of programs that wait on a thread of their own right now, and starts
    // that were dropped because a start of the same app, or four others, had not come back. At the end of
    // the line: places given up after three minutes, and new starts that Windows refused.
    let starts = commands::starts();
    lines.push(format!(
        "starts under-way={} dropped={} abandoned={} failed={}",
        starts.under_way, starts.dropped, starts.abandoned, starts.failed
    ));
    // Then the same for what is handed to Windows to open or show: under way now, dropped for want of a
    // place, places given up, and calls that ended well and badly.
    let opens = opener::counts();
    lines.push(format!(
        "opens under-way={} dropped={} abandoned={} done={} failed={}",
        opens.under_way, opens.dropped, opens.abandoned, opens.done, opens.failed
    ));
    // Last: the finding of files for Search. Numbers and one word, never a query, a name or a path.
    lines.push(shared.finder.counts().line());
    lines
}

/// Prints the surfaces and a summary of the state. For automated checks.
fn report(shared: &Shared) {
    for line in report_lines(shared) {
        println!("{line}");
    }
}

/// How many seconds a restore waits for Explorer to have a taskbar to restore.
const RESTORE_TRIES: u32 = 30;

/// How long `--quit` waits for the running copy to end. That copy ends itself by force after 15 seconds
/// (see `watchdog`), and may need a moment more to give things back. One that is still copying files that were
/// dropped on the dock takes as long as they take (`shell::stay_for_files`), which is not waited for.
const QUIT_WAIT: Duration = Duration::from_secs(20);

/// Does a job that needs no interface. Returns the exit code for the program to end with.
fn run_errand(errand: &Errand) -> i32 {
    match *errand {
        Errand::RestoreTaskbar { orphaned } => {
            // Asked for by a person while a copy is running: have that copy let go first, or it
            // would only hide the taskbar again.
            if !orphaned && desk::ask_running_copy_to_let_go() {
                thread::sleep(Duration::from_millis(1500));
            }
            let whose = if orphaned { Whose::Orphan } else { Whose::Anyone };
            log::info!("taskbar restore requested: {:?}", taskbar::restore_patiently(whose, RESTORE_TRIES));
            0
        }
        // The uninstaller's: what was on the desktop before WowOS's own picture goes back, from the record that was made then.
        Errand::RestoreWallpaper => wallpapers::restore_errand(),
        // 0: no copy that was started from this file is running any more. 1: it still is.
        Errand::Quit => {
            let Ok(exe) = std::env::current_exe() else {
                return 1;
            };
            let outcome = desk::ask_running_copy_to_quit(&exe, QUIT_WAIT);
            log::info!("quit requested: {outcome:?}");
            i32::from(outcome == desk::Leaving::StillRuns)
        }
    }
}

/// What a start does that finds another copy running.
#[derive(Debug, PartialEq, Eq)]
enum Second {
    /// It leaves without a word: the same program runs already, and its bar is there to be seen.
    Leave,
    /// It asks. The copy that runs is another file, an older WowOS in another folder most likely, and whoever starts this one would see nothing
    /// happen and take the old one for the new.
    Ask(PathBuf),
}

/// `running` is the program file of the copy that runs, if it can be known, and `own` this one's. Nobody is asked by a start that touches nothing or
/// that a test has made (safe mode, a throwaway profile, an end that was set).
fn second_start(options: &Options, profile: bool, running: Option<PathBuf>, own: Option<&Path>) -> Second {
    if options.mode == Mode::Safe || profile || options.quit_after.is_some() {
        return Second::Leave;
    }
    match (running, own) {
        (Some(running), Some(own)) if !instance::same_file(&running, own) => Second::Ask(running),
        _ => Second::Leave,
    }
}

/// Asks which of the two copies the person wants, and if it is this one, has the other quit as its own menu does, and claims the session after it.
/// If Windows starts the other one at sign-in, it starts this one from then on.
fn switch_from(running: &Path) -> Option<instance::Instance> {
    let folder = running.parent().unwrap_or(running).display().to_string();
    let question = format!("Another copy of WowOS is running. It was started from this folder:\n\n{folder}\n\nQuit it and use this one instead?");
    if !say(&question, MB_YESNO | MB_ICONQUESTION, IDYES) {
        return None;
    }
    let outcome = desk::ask_running_copy_to_quit(running, Duration::ZERO);
    log::info!("the other copy was asked to quit: {outcome:?}");
    // The claim decides, and not the end of the process: that comes a moment later, and one that is still copying files that were dropped on the
    // dock has given everything back, its claim too, and stays only for them.
    let until = Instant::now() + QUIT_WAIT;
    loop {
        if let Some(claimed) = instance::claim() {
            if autostart::names(running) && let Ok(own) = std::env::current_exe() {
                log::info!("what starts at sign-in: {:?}", autostart::change(true, &own, false));
            }
            return Some(claimed);
        }
        let holds = holds_the_session(desk::running_copy().as_deref(), running);
        if holds == Holder::Third {
            return None;
        }
        if Instant::now() >= until {
            if holds == Holder::Asked {
                say("The other copy did not quit.\n\nChoose Quit WowOS in the menu at the far left of its menu bar, and then start this one again.", MB_OK | MB_ICONWARNING, IDOK);
            }
            return None;
        }
        thread::sleep(Duration::from_millis(100));
    }
}

/// Who has the session while the copy that was asked to quit is on its way out.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    /// The copy that was asked still has its desk.
    Asked,
    /// Another one has come in between: a second double click on this one, most likely, and it is there to be seen. Nothing is to be said.
    Third,
    /// Nobody whose file can be known: the one that was asked is almost gone, or a third is just starting.
    Unknown,
}

/// `running` is the program file of the copy that has a desk now, if one has, and `asked` that of the copy that was asked to quit.
fn holds_the_session(running: Option<&Path>, asked: &Path) -> Holder {
    match running {
        None => Holder::Unknown,
        Some(file) if instance::same_file(file, asked) => Holder::Asked,
        Some(_) => Holder::Third,
    }
}

/// A message of the program itself, before it has a window. Waits for the answer, and says whether it was `yes`.
fn say(text: &str, kind: MESSAGEBOX_STYLE, yes: MESSAGEBOX_RESULT) -> bool {
    let text = HSTRING::from(text);
    // SAFETY: the strings outlive the call.
    unsafe { MessageBoxW(None, &text, w!("WowOS is already running"), kind | MB_TOPMOST | MB_SETFOREGROUND) == yes }
}

fn main() {
    // First of all, before the log looks for its folder: a script from when the program was called Oriel still keeps
    // a trial away from the person's settings and desktop with the variables it knows.
    settings::adopt_earlier_variables();
    logging::start();
    let options = Options::from_args(std::env::args().skip(1));
    if let Some(errand) = &options.errand {
        std::process::exit(run_errand(errand));
    }
    let claimed = instance::claim().or_else(|| {
        let own = std::env::current_exe().ok();
        match second_start(&options, settings::profile_in_use(), desk::running_copy(), own.as_deref()) {
            Second::Ask(running) => switch_from(&running),
            Second::Leave => None,
        }
    });
    let Some(_instance) = claimed else {
        log::info!("already running; leaving it to the first copy");
        return;
    };
    // The log is ours to keep in size from here: only the copy that runs may move the file.
    logging::own();
    // Before anything that can wait: the restore below, and the web engine after it.
    watchdog::start(&options);
    // We are the only copy, so a record of a hidden taskbar can only be from one that died.
    if taskbar::marker_path().exists() {
        let outcome = taskbar::restore_patiently(Whose::Anyone, RESTORE_TRIES);
        log::warn!("the last run left the taskbar hidden; putting it back: {outcome:?}");
    }
    log::info!("starting, version {} ({} mode)", env!("CARGO_PKG_VERSION"), options.mode.name());
    // In a development build with the dry switch on, the one line that says outward actions are off.
    dry::announce();
    // Test hook, development builds only: a restore of an old taskbar that takes long.
    watchdog::debug_stall_start();

    let setup_options = options.clone();
    watchdog::begin_setup();
    let built = tauri::Builder::default()
        .register_asynchronous_uri_scheme_protocol("icon", |context, request, responder| {
            let Some(shared) = core(context.app_handle()) else {
                return responder.respond(missing());
            };
            let key = percent_decode_str(request.uri().path().trim_start_matches('/')).decode_utf8_lossy().into_owned();
            let size = request
                .uri()
                .query()
                .and_then(|q| q.split('&').find_map(|pair| pair.strip_prefix("s=")))
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or(64);
            // The picture of one file that a page was told of. There is no stand-in for it: the page has the picture of its kind.
            if let Some(word) = key.strip_prefix(pictures::PICTURE) {
                // The newest files keep their pictures for a while, as the same file has the same word. What Search shows is the page's for
                // as long as it shows it.
                let cache = if shared.pictures.is_searchs(word) { "no-store" } else { "max-age=600" };
                return shared.pictures.picture(&shared.newest, word, size, Box::new(move |found| {
                    responder.respond(match found {
                        Some(bytes) => picture("image/png", cache, bytes),
                        None => missing(),
                    });
                }));
            }
            // Only the dock's own pictures and apps the shell knows have icons to look up. Anything
            // else (a program path, a network share, an address) is answered with the stand-in
            // straight away: Windows is not asked, nothing is cached, and the browser is told not
            // to keep it either, in case the app becomes known later.
            if !shared.icon_allowed(&key) {
                log::debug!("icon: a key the shell does not know gets the stand-in");
                let stand_in = icons::placeholder();
                return responder.respond(picture(stand_in.mime, "no-store", stand_in.bytes));
            }
            // A stand-in is Windows' answer not being there yet, and so is a picture of another size given
            // in its place: the page is told not to keep either, so that asking again later can find the
            // real one. A real picture of the size asked for keeps for ten minutes.
            let look = icons::look_in(request.uri().query());
            shared.icons.get(&key, size, look, move |found, keep| {
                let cache = if keep { "max-age=600" } else { "no-store" };
                responder.respond(picture(found.mime, cache, found.bytes.clone()))
            });
        })
        .register_uri_scheme_protocol("glass", |context, request| {
            // The page asks for the picture it was told about, by its number: the newest may have been cut for another pane than its own.
            match core(context.app_handle()).and_then(|shared| shared.glass.served(request.uri().path(), request.uri().query())) {
                // The address changes whenever the picture does, and old ones are asked for only while a page has not heard of the next.
                Some(bytes) => picture("image/png", "no-store", bytes.to_vec()),
                None => missing(),
            }
        })
        .register_asynchronous_uri_scheme_protocol(wallpapers::SCHEME, |context, request, responder| {
            // The small pictures are for the page of Settings and no other: what is drawn there is nobody else's business.
            let ask = core(context.app_handle())
                .filter(|_| context.webview_label() == wallpapers::WINDOW)
                .zip(wallpapers::ask_of(request.uri().path(), request.uri().query()));
            let Some((shared, ask)) = ask else {
                return responder.respond(missing());
            };
            // A picture of the design the page asked for is the same each time, and so may be kept for a while; what a display shows now may not.
            shared.wallpapers.paint(ask, Box::new(move |found| {
                responder.respond(match found {
                    Some(drawn) => picture("image/jpeg", if drawn.keep { "max-age=600" } else { "no-store" }, drawn.bytes),
                    None => missing(),
                });
            }));
        })
        .register_asynchronous_uri_scheme_protocol(quick::SCHEME, |context, request, responder| {
            // What is in a person's file is for the page that shows it and for no other.
            let Some(shared) = core(context.app_handle()).filter(|_| context.webview_label() == quick::LABEL) else {
                return responder.respond(missing());
            };
            let range = request.headers().get(header::RANGE).and_then(|range| range.to_str().ok()).map(str::to_owned);
            let address = request.uri().path().trim_start_matches('/');
            shared.quick.serve(&shared, address, range, move |answer| responder.respond(answer.respond()));
        })
        .invoke_handler(for_our_pages(tauri::generate_handler![
            commands::get_state,
            commands::set_setting,
            commands::change_settings,
            commands::reset_settings,
            commands::undo_settings,
            commands::open_panel,
            commands::keep_second_click,
            commands::open_newest,
            commands::open_newest_file,
            commands::panel_ready,
            commands::panel_page,
            commands::panel_close,
            commands::close_panel,
            commands::set_hit_regions,
            commands::show_previews,
            commands::previews_ready,
            commands::switcher_ready,
            commands::switcher_pick,
            commands::quick_ready,
            commands::quick_act,
            commands::preview_file,
            commands::show_windows,
            commands::overview_places,
            commands::overview_pick,
            commands::files_aim,
            commands::activate_app,
            commands::launch_app,
            commands::activate_window,
            commands::minimize_window,
            commands::close_window,
            commands::quit_app,
            commands::hide_app,
            commands::hide_others,
            commands::toggle_topmost,
            commands::arrange_window,
            commands::send_keys,
            commands::pin_app,
            commands::move_dock_app,
            commands::add_dock_folder,
            commands::move_dock_folder,
            commands::remove_dock_folder,
            commands::open_item,
            commands::find_files,
            commands::open_file,
            commands::set_volume,
            commands::toggle_mute,
            commands::set_brightness,
            commands::media_control,
            commands::set_radio,
            commands::keep_awake,
            commands::watch_sound,
            commands::watch_load,
            commands::wallpaper_info,
            commands::restore_wallpaper,
            commands::save_wallpaper,
            commands::show_saved_wallpaper,
            commands::start_taskbar_trial,
            commands::keep_taskbar_trial,
            commands::end_taskbar_trial,
            commands::choose_output,
            commands::set_app_volume,
            commands::mute_app,
            commands::run_action,
            // Used by no page: development builds only, for tests.
            #[cfg(debug_assertions)]
            commands::open_surface,
            commands::close_surface,
            commands::surface_loaded,
            commands::surface_ready,
            commands::list_apps,
            app_grid::app_grid,
            app_grid::arrange_apps,
            app_grid::grid_hide,
            app_grid::grid_at,
            peek::peek_file,
            used::note_used,
            used::forget_used,
            settings_file::save_settings_file,
            settings_file::load_settings_file,
            settings_file::choose_pictures,
            commands::get_info,
            commands::open_uri,
            #[cfg(debug_assertions)]
            commands::debug_surfaces,
            #[cfg(debug_assertions)]
            commands::debug_report,
            #[cfg(debug_assertions)]
            commands::debug_panel_page_lost,
            #[cfg(debug_assertions)]
            commands::debug_switcher,
        ]))
        .setup(move |app| {
            let handle = app.handle().clone();
            let shared = Shared::new(handle.clone(), setup_options.clone());
            app.manage(shared.clone());
            watchdog::publish(shared.clone());
            // Test hook, development builds only: a web engine that never finishes starting.
            watchdog::debug_stall_setup();

            engine::start();
            // A surface that cannot be made is not returned as an error: the toolkit would panic
            // on it, and a release build, which aborts on a panic, would end without a word to
            // the person. This says what happened, in plain words, and ends the process cleanly.
            if let Err(error) = create_surfaces(&handle, &shared) {
                watchdog::fail_start(&error);
            }
            // Nothing to draw until a menu is asked for.
            shared.engine_visible("panel", false);
            // Until the dock says where it is, its whole window lets the pointer through.
            if let Some(dock) = shared.windows.dock.get() {
                surface::set_click_through(dock, true);
            }
            shell::start(shared.clone());

            if setup_options.report {
                let shared = shared.clone();
                let spawned = thread::Builder::new().name("wowos-report".into()).spawn(move || {
                    for _ in 0..3 {
                        thread::sleep(Duration::from_secs(3));
                        report(&shared);
                    }
                });
                if let Err(error) = spawned {
                    // A test option: the report is not printed, and the program goes on.
                    log::warn!("could not start a thread for the report: {error}");
                }
            }
            // `--quit-after` is not here: the watchdog owns it, counted from the start of the
            // process, because a timer made at this point would never exist if the setup hung.
            watchdog::setup_done();
            Ok(())
        })
        .build(tauri::generate_context!());
    // Same as in the setup: say it and end, do not panic.
    let app = match built {
        Ok(app) => app,
        Err(error) => watchdog::fail_start(&format!("the interface engine could not be built: {error}")),
    };

    app.run(|handle, event| match event {
        // The first sign that the program is ending, from any quit; the watchdog's clock for
        // the ending starts here (the menu's Quit started it a moment earlier).
        RunEvent::ExitRequested { api, .. } => {
            watchdog::ending();
            if core(handle).is_some_and(|shared| shell::stay_for_files(&shared)) {
                api.prevent_exit();
            }
        }
        RunEvent::WindowEvent { label, event: WindowEvent::Focused(false), .. } => {
            if let Some(shared) = core(handle) {
                match label.as_str() {
                    // To the preview of one of its files, which is no reason to leave it.
                    page if shared.quick.gives_back(page) => {}
                    "panel" => shared.panels.lost_focus(&shared),
                    name if overlays::is_overlay(name) => shared.overlays.lost_focus(&shared, name),
                    _ => {}
                }
            }
        }
        // Settings is an ordinary window and closes like one. Alt+F4 must not destroy any other
        // surface; for those that open and close it means "dismiss".
        RunEvent::WindowEvent { label, event: WindowEvent::CloseRequested { api, .. }, .. } if label != "settings" => {
            api.prevent_close();
            if let Some(shared) = core(handle) {
                match label.as_str() {
                    "panel" => shared.panels.close(&shared, None, None),
                    name if overlays::is_overlay(name) => shared.overlays.leave(&shared, name, overview::Leave::Back),
                    _ => {}
                }
            }
        }
        // The trial of the taskbar's absence is a question that only the Settings window asks: with the window gone nobody is left to answer it,
        // and the taskbar comes back now, not when the 20 seconds are up. (A page that dies in a window that stays is for the clock of the core.)
        RunEvent::WindowEvent { label, event: WindowEvent::Destroyed, .. } if label == "settings" => {
            if let Some(shared) = core(handle) {
                shared.desk.end_trial();
            }
        }
        RunEvent::Exit => {
            if let Some(shared) = core(handle) {
                shell::stop(&shared);
            }
            log::info!("stopped");
            // Everything is given back and written down; what is left is the process itself. The
            // toolkit would now end it with `ExitProcess`, which stops every other thread first,
            // the watchdog included, and then runs the detach code of every loaded library under
            // the loader lock: a hang there would have nothing left to end it, and the process
            // would stay with the instance claimed, so that the next start finds a copy "already
            // running". Ending it directly has no such step and loses nothing (the log is not
            // buffered, settings are written by rename, the engine's processes end with their
            // host, the guard finds nothing owed). This also covers the end of a session, which
            // reaches here too. The toolkit's own tidying before that (hiding windows, dropping
            // tray icons, of which there are none) is for a process that goes on being seen.
            util::terminate_self(0);
        }
        _ => {}
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_start_beside_another_wowos_asks_and_one_beside_itself_or_made_by_a_test_does_not() {
        let own = std::env::current_exe().expect("a test knows its file");
        let other = own.parent().unwrap().join("older").join("wowos.exe");
        let start = |options: &Options, profile, running: Option<&PathBuf>| second_start(options, profile, running.cloned(), Some(&own));
        let plain = Options::default();
        assert_eq!(start(&plain, false, Some(&other)), Second::Ask(other.clone()), "an older copy in another folder");
        assert_eq!(start(&plain, false, Some(&own)), Second::Leave, "a second double click on the same program");
        assert_eq!(start(&plain, false, None), Second::Leave, "nothing is known of the one that runs");
        assert_eq!(second_start(&plain, false, Some(other.clone()), None), Second::Leave);
        // Nobody sits at a test to answer.
        assert_eq!(start(&plain, true, Some(&other)), Second::Leave);
        assert_eq!(start(&Options { mode: Mode::Safe, ..Options::default() }, false, Some(&other)), Second::Leave);
        assert_eq!(start(&Options { quit_after: Some(5), ..Options::default() }, false, Some(&other)), Second::Leave);
    }

    #[test]
    fn only_the_copy_that_was_asked_and_is_still_there_has_not_quit() {
        let own = std::env::current_exe().expect("a test knows its file");
        let other = own.parent().unwrap().join("older").join("wowos.exe");
        assert_eq!(holds_the_session(Some(&other), &other), Holder::Asked);
        assert_eq!(holds_the_session(Some(&own), &other), Holder::Third, "the same new program, started twice: the first of the two has it");
        assert_eq!(holds_the_session(None, &other), Holder::Unknown, "one that ends or begins is not blamed");
    }

    #[test]
    fn every_bar_has_the_same_page_and_is_told_its_display() {
        assert_eq!(address("bar"), "index.html?surface=bar");
        assert_eq!(address("bar-2"), "index.html?surface=bar&seat=1");
        assert_eq!(address("bar-3"), "index.html?surface=bar&seat=2");
        assert_eq!((address("dock"), address("grid")), ("index.html?surface=dock".into(), "index.html?surface=grid".into()));
    }

    #[test]
    fn the_engine_is_told_of_no_place_but_this_computer() {
        let (_, rules) = BROWSER_ARGS.split_once("--host-resolver-rules=\"").expect("the rule is given, in quotes");
        let (rules, after) = rules.split_once('"').expect("the quotes are closed");
        assert_eq!(after, "", "nothing follows that the quotes could swallow");
        let mut rules = rules.split(" , ");
        assert_eq!(rules.next(), Some("MAP * ~NOTFOUND"));
        let left: Vec<_> = rules.map(|rule| rule.strip_prefix("EXCLUDE ").expect("only exceptions follow")).collect();
        // `127.0.0.1` is where development builds get their pages from; the others are this program's own.
        assert_eq!(left, ["localhost", "*.localhost", "127.0.0.1"]);
        // A proxy would look the names up itself.
        assert!(BROWSER_ARGS.contains(" --no-proxy-server "));
    }

    #[test]
    fn the_engine_is_kept_from_the_accounts_of_the_person() {
        let lists: Vec<_> = BROWSER_ARGS.split_whitespace().filter_map(|switch| switch.strip_prefix("--disable-features=")).collect();
        let [list] = lists[..] else { panic!("the engine heeds one list only: {lists:?}") };
        for feature in ["msOneAuthWAM", "msForceOneAuthWAM"] {
            assert!(list.split(',').any(|off| off == feature), "{feature}");
        }
    }

    #[test]
    fn only_the_page_of_a_window_may_ask_for_anything() {
        let asks = |origin: Option<&'static str>, page: &str| !is_from_elsewhere(origin.map(HeaderValue::from_static).as_ref(), Url::parse(page).ok().as_ref());
        let page = "http://tauri.localhost/index.html?surface=quick";
        assert!(asks(Some("http://tauri.localhost"), page));
        assert!(asks(Some("http://127.0.0.1:1420"), "http://127.0.0.1:1420/index.html?surface=dock"), "a development build");
        assert!(asks(None, page), "the toolkit's second way");
        for other in ["http://quick.localhost", "http://icon.localhost", "https://tauri.localhost", "http://127.0.0.1:1420", "null", ""] {
            assert!(!asks(Some(other), page), "{other:?}");
        }
        assert!(!asks(Some("http://tauri.localhost"), "no address"));
    }
}
