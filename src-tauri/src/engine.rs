//! Starting the web engine, knowing when it fails, and what to do about it.
//!
//! All windows are given one engine, which is started here before the first of them is made ([`start`]). The toolkit would start one for
//! each window, always the same, but it has no way to say that what the engine writes down when one of its processes fails is not to be sent
//! to Microsoft. That has pieces of what was shown in it, and in Quick Preview this is a person's own file. So it is not sent, whatever the
//! person has agreed to for Windows, and it is not kept either.
//!
//! Every surface is a page in the one web engine (WebView2), and the engine runs as several
//! processes: a browser process, a graphics process, helpers, and a renderer that all the surfaces
//! share. When one of them ends, the engine says so (the "process failed" event). Without a
//! listener nothing happens: a renderer that died leaves every page blank, and a browser process
//! that died leaves the bar and dock as empty windows. With the taskbar hidden that is a person with no
//! taskbar and no bar, and nothing in the program would ever notice.
//!
//! So every web view gets a listener, and what it does depends on what ended:
//!
//! - the browser process: nothing in the engine works any more. The program gives up, through the
//!   watchdog: the bar and dock are put away, the taskbar is given back if it was taken, the person
//!   is told in plain words, and the process ends.
//! - the process of a frame: only Quick Preview has one, in which a file that anyone may have made is
//!   shown. The preview is closed, and nothing else is lost.
//! - a renderer (ended, or not responding) or the graphics process: the page of that
//!   surface is reloaded. A page that is reloaded recovers by itself (it asks for its state again),
//!   and this is the same thing a person would do by hand. At most three times in a minute for each
//!   surface: more than that is a failure that reloading does not cure, and the program gives up as
//!   above.
//! - anything else (a utility process such as the audio or network service, which the engine starts
//!   again by itself and which no page depends on; the sandbox helper; plug-ins; kinds this program
//!   does not know): logged only. A reload would cost a flicker and buy nothing, and counting it
//!   towards the limit would end a program whose pages were working.
//!
//! The listener itself runs inside the engine's own callback, on the main thread, possibly while
//! another surface is being made. So it does as little as it can: it counts, writes one line to the
//! log, clears the dock's solid regions (a dead dock page would leave them as a dead zone), and
//! hands the rest to a thread. The reload and every call that goes through the windowing toolkit
//! are made on that thread, never inside the callback.
//!
//! Nothing here runs on a timer. The listener is called by the engine only when something fails,
//! so the program's idle cost is unchanged.

use std::collections::{BTreeMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use wowos_shell::com::ComGuard;
use wowos_shell::{appearance, settings};
use tauri::webview::PlatformWebview;
use tauri::{AppHandle, Manager, WebviewWindow, WebviewWindowBuilder, Wry};
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_PROCESS_FAILED_KIND, COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_BROKER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_PLUGIN_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE, COREWEBVIEW2_PROCESS_FAILED_KIND_SANDBOX_HELPER_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED, COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED,
    COREWEBVIEW2_PROCESS_FAILED_REASON, CreateCoreWebView2EnvironmentWithOptions, ICoreWebView2, ICoreWebView2Controller3, ICoreWebView2Controller4,
    ICoreWebView2Environment, ICoreWebView2Environment11, ICoreWebView2EnvironmentOptions, ICoreWebView2ProcessFailedEventArgs, ICoreWebView2ProcessFailedEventArgs2,
};
use webview2_com::{CoreWebView2EnvironmentOptions, CreateCoreWebView2EnvironmentCompletedHandler, ProcessFailedEventHandler, take_pwstr, wait_with_pump};
use windows::Win32::Foundation::E_POINTER;
use windows::core::{Error, HSTRING, Interface, PCWSTR, PWSTR};

use crate::store::lock;
use crate::watchdog::{self, Why};
use crate::{overlays, overview, previews, quick, switcher};

/// How many times one surface's page may be reloaded within [`RELOAD_WINDOW`]. A page that has to
/// be reloaded a fourth time is failing for a reason that reloading does not cure.
const RELOAD_LIMIT: usize = 3;
/// The time in which [`RELOAD_LIMIT`] counts.
const RELOAD_WINDOW: Duration = Duration::from_secs(60);
/// By then the engine has written down what it has to say about a process that failed.
const WRITTEN: Duration = Duration::from_secs(10);

// One engine for all windows -------------------------------------------------------------------------

/// The engine that every window is given.
struct Engine(ICoreWebView2Environment);

// SAFETY: it is called by the main thread only. What another thread does with it is hand it on, which counts its holders, and that count
// may be changed from any thread.
unsafe impl Send for Engine {}
unsafe impl Sync for Engine {}

static ENGINE: OnceLock<Engine> = OnceLock::new();
/// Where the engine writes down its failures.
static FAILURES: OnceLock<PathBuf> = OnceLock::new();

/// Starts the engine. For the main thread, before the first window is made; that thread goes on with its messages meanwhile. If it cannot be
/// done, every window gets one from the toolkit, or an error that says what is wrong.
pub fn start() {
    // The toolkit does the same on this thread for every web view, and never takes it back either.
    std::mem::forget(ComGuard::apartment());
    match make(crate::browser_args(), &folder()) {
        Ok(engine) => {
            match failures_of(&engine) {
                Ok(folder) => {
                    FAILURES.get_or_init(|| folder);
                    forget_failures(Duration::ZERO);
                }
                Err(error) => log::info!("the web engine does not say where it writes down its failures: {error}"),
            }
            ENGINE.get_or_init(|| Engine(engine));
        }
        Err(error) => log::warn!("the web engine could not be started for all windows at once: {error}"),
    }
}

/// Where the engine keeps what it needs.
fn folder() -> PathBuf {
    settings::local_dir().join("webview")
}

fn make(arguments: String, folder: &Path) -> webview2_com::Result<ICoreWebView2Environment> {
    let (done, made) = mpsc::channel();
    let options = CoreWebView2EnvironmentOptions::default();
    // SAFETY: nobody else has the options yet, and the engine copies what it is given.
    unsafe {
        options.set_additional_browser_arguments(arguments);
        options.set_language(appearance::interface_language());
        // The name says that the program reports the engine's failures itself. It does not: nobody does.
        options.set_is_custom_crash_reporting_enabled(true);
        CreateCoreWebView2EnvironmentWithOptions(
            PCWSTR::null(),
            &HSTRING::from(folder),
            &ICoreWebView2EnvironmentOptions::from(options),
            &CreateCoreWebView2EnvironmentCompletedHandler::create(Box::new(move |outcome, engine| {
                // Nobody listens any more when waiting for it has failed.
                let _ = done.send(outcome.and_then(|()| engine.ok_or_else(|| Error::from(E_POINTER))));
                Ok(())
            })),
        )?;
    }
    Ok(wait_with_pump(made)??)
}

/// Has a window that is about to be made use the one engine.
pub fn given<'a>(window: WebviewWindowBuilder<'a, Wry, AppHandle>) -> WebviewWindowBuilder<'a, Wry, AppHandle> {
    // These two count when there is no engine yet. The toolkit also makes the folder, or another one if it is not told of this.
    let window = window.additional_browser_args(&crate::browser_args()).data_directory(folder());
    match ENGINE.get() {
        Some(engine) => window.with_environment(engine.0.clone()),
        None => window,
    }
}

fn failures_of(engine: &ICoreWebView2Environment) -> windows::core::Result<PathBuf> {
    let mut folder = PWSTR::null();
    // SAFETY: this is the thread that the engine belongs to, and the text it hands out is freed by `take_pwstr`.
    unsafe {
        engine.cast::<ICoreWebView2Environment11>()?.FailureReportFolderPath(&mut folder)?;
    }
    Ok(take_pwstr(folder).into())
}

/// Deletes what the engine has written down about its failures, after a while.
fn forget_failures(after: Duration) {
    let Some(folder) = FAILURES.get() else { return };
    // Without a thread it is done at the next start.
    let _ = thread::Builder::new().name("wowos-forget".into()).spawn(move || {
        thread::sleep(after);
        match remove_failures(folder) {
            0 => {}
            gone => log::info!("deleted what the web engine had written down about {gone} failure(s)"),
        }
    });
}

fn remove_failures(folder: &Path) -> usize {
    let Ok(files) = fs::read_dir(folder) else { return 0 };
    files.flatten().map(|file| file.path()).filter(|path| path.extension().is_some_and(|kind| kind == "dmp") && fs::remove_file(path).is_ok()).count()
}

// What each kind of failure means ---------------------------------------------------------------------

// The engine's own numbers for the kinds, named once and taken from the bindings, so that they
// cannot drift from them. A unit test pins the numbers that the comments and tests below assume, so
// that a renumbering in a newer binding fails the tests, not a person's desktop.
const BROWSER_EXITED: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED.0;
const RENDERER_EXITED: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED.0;
const RENDERER_UNRESPONSIVE: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE.0;
const FRAME_RENDERER_EXITED: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_FRAME_RENDER_PROCESS_EXITED.0;
const UTILITY_EXITED: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED.0;
const SANDBOX_HELPER_EXITED: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_SANDBOX_HELPER_PROCESS_EXITED.0;
const GPU_EXITED: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED.0;
const PLUGIN_EXITED: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_PLUGIN_PROCESS_EXITED.0;
const PLUGIN_BROKER_EXITED: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_PPAPI_BROKER_PROCESS_EXITED.0;
const UNKNOWN_EXITED: i32 = COREWEBVIEW2_PROCESS_FAILED_KIND_UNKNOWN_PROCESS_EXITED.0;

/// What a kind of failure calls for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Plan {
    /// Nothing the person would see: it goes in the log.
    Ignore,
    /// What was shown in a frame has gone, and the page around it has not.
    Frame,
    /// The page of this surface is loaded again.
    Reload,
    /// The engine is gone.
    Fatal,
}

/// The plan for a kind of failure. `None` is a failure whose kind could not be read: the page is
/// reloaded, which costs a flicker, and the limit ends a failure that keeps coming back.
fn plan(kind: Option<i32>) -> Plan {
    match kind {
        Some(BROWSER_EXITED) => Plan::Fatal,
        Some(FRAME_RENDERER_EXITED) => Plan::Frame,
        Some(RENDERER_EXITED | RENDERER_UNRESPONSIVE | GPU_EXITED) | None => Plan::Reload,
        // Utility processes (audio, network, ...: the engine restarts them itself and no page is
        // lost with one), the sandbox helper, plug-ins, "unknown", and numbers a newer engine may add.
        Some(_) => Plan::Ignore,
    }
}

/// What a failure is called in the log.
fn kind_name(kind: Option<i32>) -> &'static str {
    match kind {
        Some(BROWSER_EXITED) => "the browser process ended",
        Some(RENDERER_EXITED) => "a renderer process ended",
        Some(RENDERER_UNRESPONSIVE) => "a renderer process stopped responding",
        Some(FRAME_RENDERER_EXITED) => "a frame's renderer process ended",
        Some(UTILITY_EXITED) => "a utility process ended",
        Some(SANDBOX_HELPER_EXITED) => "the sandbox helper ended",
        Some(GPU_EXITED) => "the graphics process ended",
        Some(PLUGIN_EXITED | PLUGIN_BROKER_EXITED) => "a plug-in process ended",
        Some(UNKNOWN_EXITED) => "an unknown process ended",
        Some(_) => "a process of a kind this program does not know ended",
        None => "a process failed (its kind could not be read)",
    }
}

/// Why a process ended, in the engine's words, for the log. An out-of-memory ending is the one the
/// person can do something about.
fn reason_name(reason: i32) -> &'static str {
    const UNEXPECTED: i32 = 0;
    const UNRESPONSIVE: i32 = 1;
    const TERMINATED: i32 = 2;
    const CRASHED: i32 = 3;
    const LAUNCH_FAILED: i32 = 4;
    const OUT_OF_MEMORY: i32 = 5;
    const PROFILE_DELETED: i32 = 6;
    match reason {
        UNEXPECTED => "unexpected",
        UNRESPONSIVE => "unresponsive",
        TERMINATED => "terminated",
        CRASHED => "crashed",
        LAUNCH_FAILED => "could not be launched",
        OUT_OF_MEMORY => "out of memory",
        PROFILE_DELETED => "profile deleted",
        _ => "unknown reason",
    }
}

/// The reloads of one surface, newest last, so that the number in the last minute is known.
#[derive(Debug, Default)]
struct Reloads {
    at: VecDeque<Instant>,
}

impl Reloads {
    const fn new() -> Reloads {
        Reloads { at: VecDeque::new() }
    }

    /// Whether another reload is within the limit at `now`; if it is, it is counted. One that is
    /// refused is not counted: what follows is the end of the program, not another try.
    fn allow(&mut self, now: Instant) -> bool {
        while let Some(&oldest) = self.at.front() {
            if now.saturating_duration_since(oldest) >= RELOAD_WINDOW {
                self.at.pop_front();
            } else {
                break;
            }
        }
        if self.at.len() >= RELOAD_LIMIT {
            return false;
        }
        self.at.push_back(now);
        true
    }

    /// How many are counted now.
    fn len(&self) -> usize {
        self.at.len()
    }
}

/// Why the program gives up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum GiveUp {
    /// The browser process is gone: nothing in the engine can be recovered.
    BrowserExited,
    /// One surface's page has been reloaded as often as it may be in a minute.
    TooManyReloads,
}

/// What is done about one failure.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    Ignore,
    /// Close what has the frame. It is not counted: a file that cannot be shown ends as many processes as it is looked at.
    CloseFrame,
    /// Reload the page; this is the `recent`th reload of it in the last minute.
    Reload { recent: usize },
    GiveUp(GiveUp),
}

/// What to do about a failure of `kind` on a surface whose reloads so far are `reloads`. Pure.
fn decide(kind: Option<i32>, reloads: &mut Reloads, now: Instant) -> Action {
    match plan(kind) {
        Plan::Ignore => Action::Ignore,
        Plan::Frame => Action::CloseFrame,
        Plan::Fatal => Action::GiveUp(GiveUp::BrowserExited),
        Plan::Reload if reloads.allow(now) => Action::Reload { recent: reloads.len() },
        Plan::Reload => Action::GiveUp(GiveUp::TooManyReloads),
    }
}

/// What else, besides the reload, a surface needs when its page is lost. A page that is reloaded
/// starts from nothing: an open menu or overlay would stay on screen, blank, and nobody could
/// dismiss it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Cleanup {
    Nothing,
    /// The panel window is shown or hidden by the core, so the core closes it.
    Panel,
    /// Search, the App Grid and the view of all windows likewise.
    Overlay,
    /// And the previews over the dock.
    Previews,
    /// And the App Switcher.
    Switcher,
    /// And Quick Preview.
    Quick,
}

fn cleanup_for(label: &str) -> Cleanup {
    match label {
        "panel" => Cleanup::Panel,
        name if overlays::is_overlay(name) => Cleanup::Overlay,
        previews::LABEL => Cleanup::Previews,
        switcher::LABEL => Cleanup::Switcher,
        quick::LABEL => Cleanup::Quick,
        _ => Cleanup::Nothing,
    }
}

// What is known about each surface -----------------------------------------------------------------

/// One surface's side of the story: whether the listener is in place, what has happened to it.
#[derive(Debug)]
struct Surface {
    /// The listener is registered on the surface's current web view.
    watching: bool,
    /// The process id of the engine's browser process, as the surface's web view reported it.
    browser_pid: Option<u32>,
    reloads: Reloads,
    /// Failures reported for it, whatever was done about them.
    failures: u32,
    /// Reloads started for it, in all.
    reloaded: u32,
    /// The scale its current web view was told to draw at (see `set_scale`).
    scale: Option<f64>,
}

impl Surface {
    const fn new() -> Surface {
        Surface { watching: false, browser_pid: None, reloads: Reloads::new(), failures: 0, reloaded: 0, scale: None }
    }

    /// Notes the scale its web view is to draw at. False when it has been told that one already.
    fn rescale(&mut self, scale: f64) -> bool {
        self.scale.replace(scale) != Some(scale)
    }
}

/// Every surface that has had a listener put on it, by label. A surface that is made again (the
/// overlays are given up when idle, Settings when closed) keeps its record, so that the limit counts
/// across its lives.
struct Registry {
    surfaces: BTreeMap<String, Surface>,
    /// The latest failure of any surface, and what was done: one line for the report.
    last: Option<String>,
    /// Failures made up by the debug hook, in all.
    injected: u32,
}

impl Registry {
    const fn new() -> Registry {
        Registry { surfaces: BTreeMap::new(), last: None, injected: 0 }
    }

    fn surface(&mut self, label: &str) -> &mut Surface {
        self.surfaces.entry(label.to_owned()).or_insert_with(Surface::new)
    }

    /// Counts one failure on `label` and says what to do about it. The only place the counts
    /// change; no tauri call, no thread.
    fn on_failure(&mut self, label: &str, kind: Option<i32>, now: Instant, injected: bool) -> Action {
        let surface = self.surface(label);
        surface.failures = surface.failures.saturating_add(1);
        let action = decide(kind, &mut surface.reloads, now);
        if matches!(action, Action::Reload { .. }) {
            surface.reloaded = surface.reloaded.saturating_add(1);
        }
        if injected {
            self.injected = self.injected.saturating_add(1);
        }
        action
    }
}

static REGISTRY: Mutex<Registry> = Mutex::new(Registry::new());

/// What the report says about one surface.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Stats {
    pub label: String,
    pub watching: bool,
    pub failures: u32,
    pub reloads: u32,
    pub browser_pid: Option<u32>,
}

/// The surfaces in the order the report lists them.
fn rank(label: &str) -> usize {
    let order = ["bar", "dock", "panel", "search", "grid", overview::LABEL, "settings", previews::LABEL, switcher::LABEL, quick::LABEL];
    order.iter().position(|known| *known == label).unwrap_or(usize::MAX)
}

/// What is known about each surface that has a listener or had one.
pub fn stats() -> Vec<Stats> {
    let registry = lock(&REGISTRY);
    let mut all: Vec<Stats> = registry
        .surfaces
        .iter()
        .map(|(label, s)| Stats { label: label.clone(), watching: s.watching, failures: s.failures, reloads: s.reloaded, browser_pid: s.browser_pid })
        .collect();
    all.sort_by_key(|s| rank(&s.label));
    all
}

/// Whether the failure listener is in place on this surface's web view. The takeover of the taskbar
/// asks this of the bar and the dock: with no listener on one of them, a page process that ended
/// would leave it blank and nothing in the program would know.
pub fn watching(label: &str) -> bool {
    lock(&REGISTRY).surfaces.get(label).is_some_and(|s| s.watching)
}

/// For a surface's line in the report: whether its listener is in place, and how often its page
/// has been reloaded. Appended to the line, so that the fields before it stay where they were.
pub fn surface_suffix(label: &str) -> String {
    let registry = lock(&REGISTRY);
    let (watching, reloaded) = registry.surfaces.get(label).map_or((false, 0), |s| (s.watching, s.reloaded));
    format!(" watch={watching} reloads={reloaded}")
}

/// One line for the report: the engine's browser process (the one to look for when a test ends a
/// process of the engine), how much has failed, and what was done about the latest failure.
pub fn summary_line() -> String {
    let registry = lock(&REGISTRY);
    let pid = registry.surfaces.values().find_map(|s| s.browser_pid).map_or("none".to_owned(), |pid| pid.to_string());
    let failures: u32 = registry.surfaces.values().map(|s| s.failures).sum();
    let reloads: u32 = registry.surfaces.values().map(|s| s.reloaded).sum();
    let watched: Vec<&str> = registry.surfaces.iter().filter(|(_, s)| s.watching).map(|(label, _)| label.as_str()).collect();
    format!(
        "engine browser-pid={pid} watched={} failures={failures} reloads={reloads} injected={} test-hook={} last={}",
        if watched.is_empty() { "none".to_owned() } else { watched.join(",") },
        registry.injected,
        test_hook_spec().unwrap_or_else(|| "none".to_owned()),
        registry.last.as_deref().unwrap_or("none"),
    )
}

// The listener --------------------------------------------------------------------------------------

/// Puts a listener for the engine's failures on this surface's web view. Called right after the
/// window is made. Safe to call from any thread: on the main thread the listener is in place when
/// this returns, from another it is put in place by the main thread a moment later (the report
/// says which surfaces have it).
pub fn watch(window: &WebviewWindow) {
    let label = window.label().to_owned();
    let app = window.app_handle().clone();
    {
        // A surface made again starts unwatched until its new web view has the listener.
        let mut registry = lock(&REGISTRY);
        let surface = registry.surface(&label);
        surface.watching = false;
        surface.browser_pid = None;
        surface.scale = None;
    }
    start_test_hook(&app);
    let named = label.clone();
    if let Err(error) = window.with_webview(move |platform| register(&app, &named, &platform)) {
        log::warn!("{label}: cannot watch the web engine: {error}");
    }
}

/// Has the page of a surface drawn at `scale` pixels for each of its own from now on: the scale of the display it is on,
/// with Windows' Text size in it, by which the core places the surface's window. Safe to call from any thread, and often.
///
/// Left to itself the engine finds the same scale out, but only once the window is on that display, when the page has
/// already been told to draw for another one. Settings is left to it: the person moves that window from one display to
/// another.
pub fn set_scale(app: &AppHandle, label: &str, scale: f64) {
    if !lock(&REGISTRY).surface(label).rescale(scale) {
        return;
    }
    let Some(window) = app.get_webview_window(label) else { return };
    let named = label.to_owned();
    let asked = window.with_webview(move |platform| {
        if let Err(error) = draw_at(&platform, scale) {
            log::warn!("{named}: the web engine keeps to a scale of its own: {error}");
        }
    });
    if let Err(error) = asked {
        log::warn!("{label}: cannot tell the web engine its scale: {error}");
    }
}

/// Runs on the main thread, which is the one the web view's interfaces belong to.
fn draw_at(platform: &PlatformWebview, scale: f64) -> windows::core::Result<()> {
    // SAFETY: the controller is the live one of this surface's web view and this is the thread that owns it.
    unsafe {
        let controller = platform.controller().cast::<ICoreWebView2Controller3>()?;
        // Otherwise the engine goes back to its own finding when the window moves.
        controller.SetShouldDetectMonitorScaleChanges(false)?;
        controller.SetRasterizationScale(scale)
    }
}

/// Keeps the engine from taking what is dragged over the page from another program: it would show "copy", and a file that is let
/// go would be opened in place of the page.
fn refuse_drops(platform: &PlatformWebview) -> windows::core::Result<()> {
    // SAFETY: the controller is the live one of this surface's web view and this is the thread that owns it.
    unsafe { platform.controller().cast::<ICoreWebView2Controller4>()?.SetAllowExternalDrop(false) }
}

/// Runs on the main thread, which is the one the web view's interfaces belong to.
fn register(app: &AppHandle, label: &str, platform: &PlatformWebview) {
    if let Err(error) = refuse_drops(platform) {
        log::warn!("{label}: the web engine still takes files that are dropped on it: {error}");
    }
    match add_listener(app, label, platform) {
        Ok(pid) => {
            let mut registry = lock(&REGISTRY);
            let surface = registry.surface(label);
            surface.watching = true;
            surface.browser_pid = pid;
            drop(registry);
            log::info!("{label}: watching the web engine (browser process {})", pid.map_or("unknown".to_owned(), |p| p.to_string()));
        }
        Err(error) => log::warn!("{label}: cannot watch the web engine: {error}"),
    }
}

/// Puts the listener on the web view. Answers with the process id of the engine's browser process,
/// if the web view would tell.
fn add_listener(app: &AppHandle, label: &str, platform: &PlatformWebview) -> windows::core::Result<Option<u32>> {
    // SAFETY: the controller is the live one of this surface's web view and this is the thread
    // that owns it; the call only asks it for the web view proper.
    let core = unsafe { platform.controller().CoreWebView2() }?;
    let mut raw_pid = 0u32;
    // SAFETY: the pointer is to a local that outlives the call.
    let pid = unsafe { core.BrowserProcessId(&mut raw_pid) }.ok().map(|()| raw_pid);

    let (app, name) = (app.clone(), label.to_owned());
    let handler = ProcessFailedEventHandler::create(Box::new(
        move |_sender: Option<ICoreWebView2>, args: Option<ICoreWebView2ProcessFailedEventArgs>| {
            let (kind, details) = read(args);
            on_failed(&app, &name, kind, &details, false);
            Ok(())
        },
    ));
    let mut token = 0i64;
    // SAFETY: the web view keeps its own reference to the handler from here on, for as long as it
    // lives; the pointer is to a local that outlives the call. The handler is never taken off: it
    // goes when the web view does.
    unsafe { core.add_ProcessFailed(&handler, &mut token) }?;
    Ok(pid)
}

/// What the engine said besides the kind, when it said it. For the log.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Details {
    reason: Option<i32>,
    exit_code: Option<i32>,
}

/// Reads what the engine passed to the listener. A part that cannot be read is left out: this must
/// never keep the failure itself from being dealt with.
fn read(args: Option<ICoreWebView2ProcessFailedEventArgs>) -> (Option<i32>, Details) {
    let Some(args) = args else {
        return (None, Details::default());
    };
    let mut raw_kind = COREWEBVIEW2_PROCESS_FAILED_KIND(-1);
    // SAFETY: `args` is the live object the engine handed to the listener; the pointers are to
    // locals that outlive the calls.
    let kind = unsafe { args.ProcessFailedKind(&mut raw_kind) }.ok().map(|()| raw_kind.0);
    let mut details = Details::default();
    // Older runtimes do not have the second interface; the kind alone is then all there is.
    if let Ok(more) = args.cast::<ICoreWebView2ProcessFailedEventArgs2>() {
        let (mut reason, mut code) = (COREWEBVIEW2_PROCESS_FAILED_REASON(-1), 0i32);
        // SAFETY: as above.
        unsafe {
            details.reason = more.Reason(&mut reason).ok().map(|()| reason.0);
            details.exit_code = more.ExitCode(&mut code).ok().map(|()| code);
        }
    }
    (kind, details)
}

/// One line about a failure, for the log.
fn headline(label: &str, kind: Option<i32>, details: &Details, injected: bool) -> String {
    let mut text = format!("engine: {label}: {}", kind_name(kind));
    if let Some(reason) = details.reason {
        text.push_str(&format!(" (reason: {}", reason_name(reason)));
        if let Some(code) = details.exit_code {
            text.push_str(&format!(", exit code {code:#x}"));
        }
        text.push(')');
    }
    if injected {
        text.push_str(" [made up by WOWOS_ENGINE_TEST]");
    }
    text
}

/// A failure was reported for `label`. Called by the engine's callback, on the main thread, and by
/// the debug hook. Short and never blocking: see the top of the file for why.
fn on_failed(app: &AppHandle, label: &str, kind: Option<i32>, details: &Details, injected: bool) {
    // Taking the program down makes the engine report processes ending; that is not news.
    if watchdog::is_ending() {
        log::info!("{}; ignored: the program is ending", headline(label, kind, details, injected));
        return;
    }
    let (action, line) = {
        let mut registry = lock(&REGISTRY);
        let action = registry.on_failure(label, kind, Instant::now(), injected);
        let what = match action {
            Action::Ignore => "no action".to_owned(),
            Action::CloseFrame => "closing what it was shown in".to_owned(),
            Action::Reload { recent } => format!("reloading its page ({recent} of {RELOAD_LIMIT} in the last {} s)", RELOAD_WINDOW.as_secs()),
            Action::GiveUp(GiveUp::BrowserExited) => "the engine is gone: giving up".to_owned(),
            Action::GiveUp(GiveUp::TooManyReloads) => {
                format!("{RELOAD_LIMIT} reloads in the last {} s did not hold: giving up", RELOAD_WINDOW.as_secs())
            }
        };
        let line = format!("{}: {what}", headline(label, kind, details, injected));
        registry.last = Some(format!("{label}: {} -> {what}", kind_name(kind)));
        (action, line)
    };
    match action {
        Action::Ignore => log::info!("{line}"),
        _ => log::warn!("{line}"),
    }

    // The dock's solid regions belong to a page that is gone, and keep a dead zone where the dock
    // was until a page replaces them. A page that is reloaded sends them again; when giving up
    // the watchdog clears them as well, but not before its thread is running.
    if (label == "dock" && matches!(action, Action::Reload { .. })) || matches!(action, Action::GiveUp(_)) {
        if let Some(shared) = crate::core(app) {
            shared.pointer.set_regions(Vec::new());
        }
    }

    forget_failures(WRITTEN);
    match action {
        Action::Ignore => {}
        Action::CloseFrame => {
            let app = app.clone();
            // On a thread of its own, for the same reason as a reload. Without one it stays until the person closes it.
            let _ = thread::Builder::new().name("wowos-recover".into()).spawn(move || {
                if let Some(shared) = crate::core(&app) {
                    shared.quick.close(&shared);
                }
            });
        }
        Action::Reload { .. } => {
            if !start_recovery(app, label) {
                // No thread to do it on: the computer is out of memory, which is how this tends to
                // start. Ending cleanly is better than a blank bar.
                watchdog::give_up(Why::EngineDied(format!("{label}: no thread to reload its page with")));
            }
        }
        Action::GiveUp(GiveUp::BrowserExited) => watchdog::give_up(Why::EngineDied(format!("{label}: the browser process ended"))),
        Action::GiveUp(GiveUp::TooManyReloads) => watchdog::give_up(Why::EngineDied(format!(
            "{label}: its page process failed again after {RELOAD_LIMIT} reloads in {} s",
            RELOAD_WINDOW.as_secs()
        ))),
    }
}

/// Starts the thread that reloads the page. False if there is no thread to be had.
fn start_recovery(app: &AppHandle, label: &str) -> bool {
    let (app, label) = (app.clone(), label.to_owned());
    thread::Builder::new().name("wowos-recover".into()).spawn(move || recover(&app, &label)).is_ok()
}

/// Reloads a surface's page. On a thread of its own, because the calls here go through the
/// windowing toolkit and its locks, which the code that was running when the engine called the
/// listener may be holding.
fn recover(app: &AppHandle, label: &str) {
    if watchdog::is_ending() {
        return;
    }
    if let Some(shared) = crate::core(app) {
        match cleanup_for(label) {
            // Closed, and then nothing sent to the panel's page is heard until the reloaded page says
            // it is listening again (the panel asked for in between is sent when it does).
            Cleanup::Panel => {
                shared.panels.close(&shared, None, None);
                shared.panels.page_lost();
            }
            Cleanup::Overlay => shared.overlays.close(&shared, label),
            Cleanup::Previews => shared.previews.page_lost(&shared),
            Cleanup::Switcher => shared.switcher.page_lost(&shared),
            Cleanup::Quick => shared.quick.page_lost(&shared),
            Cleanup::Nothing => {}
        }
    }
    match app.get_webview_window(label) {
        Some(window) => match window.reload() {
            Ok(()) => log::info!("{label}: its page is being reloaded"),
            Err(error) => log::warn!("{label}: its page could not be reloaded: {error}"),
        },
        // The overlays and Settings come and go; one that is already gone needs nothing.
        None => log::info!("{label}: no window to reload (it was closed meanwhile)"),
    }
}

// The test hook. Development builds only -----------------------------------------------------------

/// `WOWOS_ENGINE_TEST=<surface>:<seconds>[:<kind>]`, several separated by commas: that many seconds
/// after the bar and dock pages are up, the program behaves as if the named surface's page process
/// had ended, and goes the same way a real failure goes (the count, the reload, the limit of three
/// in a minute, giving up), without anything having to be ended by hand. The kind is `renderer`
/// (the default), `hung`, `frame`, `utility`, `gpu`, `browser`, `sandbox`, or the engine's number.
/// `bar:3,bar:4,bar:5,bar:6` is four failures of the bar page in four seconds: three reloads, then
/// the program gives up. Not compiled into release builds.
#[cfg(debug_assertions)]
#[derive(Clone, Debug, PartialEq, Eq)]
struct Made {
    label: String,
    after: Duration,
    kind: i32,
}

#[cfg(debug_assertions)]
fn parse_kind(word: &str) -> Option<i32> {
    match word.trim().to_ascii_lowercase().as_str() {
        "" | "renderer" | "render" | "page" => Some(RENDERER_EXITED),
        "hung" | "unresponsive" => Some(RENDERER_UNRESPONSIVE),
        "frame" => Some(FRAME_RENDERER_EXITED),
        "utility" => Some(UTILITY_EXITED),
        "gpu" => Some(GPU_EXITED),
        "browser" => Some(BROWSER_EXITED),
        "sandbox" => Some(SANDBOX_HELPER_EXITED),
        number => number.parse().ok(),
    }
}

/// Reads the hook's text. An entry that cannot be read is left out, and said so in the log.
#[cfg(debug_assertions)]
fn parse_hook(text: &str) -> Vec<Made> {
    let mut made = Vec::new();
    for entry in text.split(',').map(str::trim).filter(|e| !e.is_empty()) {
        let mut parts = entry.splitn(3, ':');
        let label = parts.next().unwrap_or("").trim();
        let after = parts.next().and_then(|s| s.trim().parse::<f64>().ok()).and_then(|s| Duration::try_from_secs_f64(s).ok());
        let kind = parse_kind(parts.next().unwrap_or(""));
        match (label.is_empty(), after, kind) {
            (false, Some(after), Some(kind)) => made.push(Made { label: label.to_owned(), after, kind }),
            _ => log::warn!("WOWOS_ENGINE_TEST: cannot read {entry:?}; it needs <surface>:<seconds>[:<kind>]"),
        }
    }
    // In the order they are due; entries due together keep the order they were written in.
    made.sort_by_key(|m| m.after);
    made
}

#[cfg(debug_assertions)]
fn test_hook_spec() -> Option<String> {
    std::env::var("WOWOS_ENGINE_TEST").ok().filter(|text| !text.trim().is_empty())
}

#[cfg(not(debug_assertions))]
fn test_hook_spec() -> Option<String> {
    None
}

/// Starts the hook's thread, once, if the variable is set. It waits for the pages, as the program
/// does, and then keeps to its timetable.
#[cfg(debug_assertions)]
fn start_test_hook(app: &AppHandle) {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        let Some(text) = test_hook_spec() else { return };
        let made = parse_hook(&text);
        if made.is_empty() {
            return;
        }
        log::warn!("debug hook: WOWOS_ENGINE_TEST makes up {} failure(s) of the engine: {text}", made.len());
        let app = app.clone();
        let spawned = thread::Builder::new().name("wowos-engine-test".into()).spawn(move || {
            // The pages are what the timetable counts from; a start that never gets there ends
            // this thread without a word, as it ends the rest of the program.
            if !watchdog::wait_for_pages() {
                return;
            }
            let up = Instant::now();
            for m in made {
                // A time too far off to be written down is no time at all.
                let Some(due) = up.checked_add(m.after) else { continue };
                thread::sleep(due.saturating_duration_since(Instant::now()));
                if watchdog::is_ending() {
                    return;
                }
                on_failed(&app, &m.label, Some(m.kind), &Details::default(), true);
            }
        });
        if spawned.is_err() {
            log::warn!("debug hook: WOWOS_ENGINE_TEST could not start its thread");
        }
    });
}

#[cfg(not(debug_assertions))]
fn start_test_hook(_app: &AppHandle) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, seconds: u64) -> Instant {
        base + Duration::from_secs(seconds)
    }

    #[test]
    fn what_the_engine_wrote_down_is_deleted_and_nothing_else() {
        let folder = std::env::temp_dir().join(format!("wowos-failures-{}", std::process::id()));
        fs::create_dir_all(folder.join("folder.dmp")).expect("the folder is made");
        for name in ["one.dmp", "two.dmp", "metadata", "dmp"] {
            fs::write(folder.join(name), "x").expect("the file is written");
        }
        assert_eq!(remove_failures(&folder), 2);
        let mut left: Vec<_> = fs::read_dir(&folder).expect("it is there").flatten().map(|file| file.file_name()).collect();
        left.sort();
        assert_eq!(left, ["dmp", "folder.dmp", "metadata"]);
        let _ = fs::remove_dir_all(&folder);
        assert_eq!(remove_failures(&folder), 0);
    }

    /// The numbers the code uses are the engine's.
    #[test]
    fn the_kinds_are_the_numbers_the_bindings_use() {
        assert_eq!(BROWSER_EXITED, 0);
        assert_eq!(RENDERER_EXITED, 1);
        assert_eq!(RENDERER_UNRESPONSIVE, 2);
        assert_eq!(FRAME_RENDERER_EXITED, 3);
        assert_eq!(UTILITY_EXITED, 4);
        assert_eq!(SANDBOX_HELPER_EXITED, 5);
        assert_eq!(GPU_EXITED, 6);
        assert_eq!((PLUGIN_EXITED, PLUGIN_BROKER_EXITED, UNKNOWN_EXITED), (7, 8, 9));
    }

    #[test]
    fn the_browser_process_ending_is_fatal() {
        assert_eq!(plan(Some(COREWEBVIEW2_PROCESS_FAILED_KIND_BROWSER_PROCESS_EXITED.0)), Plan::Fatal);
    }

    #[test]
    fn a_renderer_or_the_graphics_process_ending_or_hanging_means_a_reload() {
        for kind in [
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED,
            COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_UNRESPONSIVE,
            COREWEBVIEW2_PROCESS_FAILED_KIND_GPU_PROCESS_EXITED,
        ] {
            assert_eq!(plan(Some(kind.0)), Plan::Reload, "{kind:?}");
        }
    }

    #[test]
    fn a_file_that_ends_the_process_it_is_shown_in_ends_nothing_else() {
        let base = Instant::now();
        let mut registry = Registry::new();
        for second in 0..10 {
            assert_eq!(registry.on_failure("quick", Some(FRAME_RENDERER_EXITED), at(base, second), false), Action::CloseFrame);
        }
        assert_eq!((registry.surface("quick").failures, registry.surface("quick").reloaded), (10, 0));
        assert_eq!(registry.on_failure("quick", Some(RENDERER_EXITED), at(base, 10), false), Action::Reload { recent: 1 });
    }

    #[test]
    fn a_utility_process_ending_is_only_logged_and_never_counts_towards_giving_up() {
        assert_eq!(plan(Some(COREWEBVIEW2_PROCESS_FAILED_KIND_UTILITY_PROCESS_EXITED.0)), Plan::Ignore);
        // A service that keeps ending (some security products do that to the network service)
        // must not use up the reloads of the surface, nor end the program.
        let base = Instant::now();
        let mut registry = Registry::new();
        for second in 0..30 {
            assert_eq!(registry.on_failure("bar", Some(UTILITY_EXITED), at(base, second), false), Action::Ignore);
        }
        assert_eq!((registry.surface("bar").failures, registry.surface("bar").reloaded), (30, 0));
        assert!(matches!(registry.on_failure("bar", Some(RENDERER_EXITED), at(base, 30), false), Action::Reload { recent: 1 }));
    }

    #[test]
    fn the_rest_is_only_logged() {
        // The utility processes, the sandbox helper, the two plug-in kinds, "unknown", and numbers
        // from a newer engine.
        for kind in [4, 5, 7, 8, 9, 10, 99, -1] {
            assert_eq!(plan(Some(kind)), Plan::Ignore, "{kind}");
        }
    }

    #[test]
    fn a_failure_whose_kind_cannot_be_read_is_treated_as_a_page_to_reload() {
        assert_eq!(plan(None), Plan::Reload);
    }

    #[test]
    fn three_reloads_in_a_minute_are_allowed_and_the_fourth_is_not() {
        let base = Instant::now();
        let mut reloads = Reloads::default();
        assert!(reloads.allow(at(base, 0)));
        assert!(reloads.allow(at(base, 10)));
        assert!(reloads.allow(at(base, 20)));
        assert!(!reloads.allow(at(base, 21)));
        assert!(!reloads.allow(at(base, 59)));
        // The refused tries were not counted.
        assert_eq!(reloads.len(), 3);
    }

    #[test]
    fn a_reload_is_allowed_again_once_the_oldest_is_a_minute_old() {
        let base = Instant::now();
        let mut reloads = Reloads::default();
        for second in [0, 30, 50] {
            assert!(reloads.allow(at(base, second)));
        }
        assert!(!reloads.allow(at(base, 59)), "the one at 0 is 59 seconds old");
        assert!(reloads.allow(at(base, 60)), "the one at 0 is 60 seconds old: out of the window");
        // Now 30, 50 and 60 count; the next place is when 30 is a minute old.
        assert!(!reloads.allow(at(base, 89)));
        assert!(reloads.allow(at(base, 90)));
        assert_eq!(reloads.len(), 3);
    }

    #[test]
    fn a_long_quiet_time_forgets_everything() {
        let base = Instant::now();
        let mut reloads = Reloads::default();
        for second in [0, 1, 2] {
            assert!(reloads.allow(at(base, second)));
        }
        for second in [1000, 1001, 1002] {
            assert!(reloads.allow(at(base, second)));
        }
        assert_eq!(reloads.len(), 3);
    }

    #[test]
    fn the_browser_process_ending_gives_up_and_does_not_use_up_a_reload() {
        let mut reloads = Reloads::default();
        let action = decide(Some(BROWSER_EXITED), &mut reloads, Instant::now());
        assert_eq!(action, Action::GiveUp(GiveUp::BrowserExited));
        assert_eq!(reloads.len(), 0);
    }

    #[test]
    fn a_renderer_ending_reloads_three_times_and_then_gives_up() {
        let base = Instant::now();
        let mut reloads = Reloads::default();
        for (second, recent) in [(0, 1), (5, 2), (10, 3)] {
            assert_eq!(decide(Some(RENDERER_EXITED), &mut reloads, at(base, second)), Action::Reload { recent });
        }
        assert_eq!(decide(Some(RENDERER_EXITED), &mut reloads, at(base, 15)), Action::GiveUp(GiveUp::TooManyReloads));
        // Whichever of the reloading kinds it is, they share the one limit.
        assert_eq!(decide(Some(GPU_EXITED), &mut reloads, at(base, 16)), Action::GiveUp(GiveUp::TooManyReloads));
        // And a minute after the first, one is allowed again.
        assert_eq!(decide(Some(GPU_EXITED), &mut reloads, at(base, 61)), Action::Reload { recent: 3 });
    }

    #[test]
    fn what_is_only_logged_does_not_use_up_reloads() {
        let base = Instant::now();
        let mut reloads = Reloads::default();
        for second in 0..10 {
            assert_eq!(decide(Some(SANDBOX_HELPER_EXITED), &mut reloads, at(base, second)), Action::Ignore);
        }
        assert_eq!(reloads.len(), 0);
        assert_eq!(decide(Some(RENDERER_EXITED), &mut reloads, at(base, 10)), Action::Reload { recent: 1 });
    }

    #[test]
    fn each_surface_counts_on_its_own() {
        let base = Instant::now();
        let mut registry = Registry::new();
        for second in [0, 1, 2] {
            assert!(matches!(registry.on_failure("bar", Some(RENDERER_EXITED), at(base, second), false), Action::Reload { .. }));
        }
        assert_eq!(registry.on_failure("bar", Some(RENDERER_EXITED), at(base, 3), false), Action::GiveUp(GiveUp::TooManyReloads));
        // The dock has had nothing yet.
        assert_eq!(registry.on_failure("dock", Some(RENDERER_EXITED), at(base, 3), false), Action::Reload { recent: 1 });
        assert_eq!((registry.surface("bar").failures, registry.surface("bar").reloaded), (4, 3));
        assert_eq!((registry.surface("dock").failures, registry.surface("dock").reloaded), (1, 1));
    }

    #[test]
    fn a_failure_made_up_by_the_hook_is_counted_as_one() {
        let mut registry = Registry::new();
        registry.on_failure("panel", Some(RENDERER_EXITED), Instant::now(), true);
        registry.on_failure("panel", Some(RENDERER_EXITED), Instant::now(), false);
        assert_eq!(registry.injected, 1);
        assert_eq!(registry.surface("panel").reloaded, 2);
    }

    #[test]
    fn a_surface_is_watched_only_once_its_listener_is_in_place() {
        // Labels no other test uses: the registry is one for the whole program.
        assert!(!watching("watch-test-unknown"), "a surface nobody registered is not watched");
        lock(&REGISTRY).surface("watch-test-pending");
        assert!(!watching("watch-test-pending"), "known, but its listener is not in place yet");
        lock(&REGISTRY).surface("watch-test-pending").watching = true;
        assert!(watching("watch-test-pending"));
        // Made again (Search, the App Grid, Settings): unwatched until the new web view has it.
        lock(&REGISTRY).surface("watch-test-pending").watching = false;
        assert!(!watching("watch-test-pending"));
    }

    #[test]
    fn the_report_says_whether_a_surface_is_watched_and_how_often_it_was_reloaded() {
        // Labels no other test uses: the registry is one for the whole program.
        assert_eq!(surface_suffix("report-test-unknown"), " watch=false reloads=0");
        {
            let mut registry = lock(&REGISTRY);
            let surface = registry.surface("report-test-known");
            surface.watching = true;
            surface.browser_pid = Some(4242);
        }
        assert_eq!(surface_suffix("report-test-known"), " watch=true reloads=0");
        lock(&REGISTRY).on_failure("report-test-known", Some(RENDERER_EXITED), Instant::now(), false);
        assert_eq!(surface_suffix("report-test-known"), " watch=true reloads=1");
        let found = stats().into_iter().find(|s| s.label == "report-test-known");
        assert_eq!(
            found,
            Some(Stats { label: "report-test-known".into(), watching: true, failures: 1, reloads: 1, browser_pid: Some(4242) })
        );
        assert!(summary_line().starts_with("engine browser-pid="));
    }

    #[test]
    fn a_lost_menu_or_overlay_is_closed_before_its_page_is_reloaded() {
        assert_eq!(cleanup_for("panel"), Cleanup::Panel);
        assert_eq!(cleanup_for("search"), Cleanup::Overlay);
        assert_eq!(cleanup_for("grid"), Cleanup::Overlay);
        assert_eq!(cleanup_for("overview"), Cleanup::Overlay);
        assert_eq!(cleanup_for("previews"), Cleanup::Previews);
        assert_eq!(cleanup_for("switcher"), Cleanup::Switcher);
        assert_eq!(cleanup_for("quick"), Cleanup::Quick);
        for label in ["bar", "dock", "settings", ""] {
            assert_eq!(cleanup_for(label), Cleanup::Nothing, "{label}");
        }
    }

    #[test]
    fn the_report_lists_surfaces_in_the_order_people_think_of_them() {
        let mut labels = vec!["settings", "overview", "grid", "bar", "search", "panel", "dock", "other"];
        labels.sort_by_key(|l| rank(l));
        assert_eq!(labels, ["bar", "dock", "panel", "search", "grid", "overview", "settings", "other"]);
    }

    #[test]
    fn the_log_names_what_ended_and_why() {
        let details = Details { reason: Some(5), exit_code: Some(-1073741819) };
        let text = headline("bar", Some(RENDERER_EXITED), &details, false);
        assert_eq!(text, "engine: bar: a renderer process ended (reason: out of memory, exit code 0xc0000005)");
        let bare = headline("dock", None, &Details::default(), true);
        assert_eq!(bare, "engine: dock: a process failed (its kind could not be read) [made up by WOWOS_ENGINE_TEST]");
        assert_eq!(reason_name(99), "unknown reason");
        assert!(kind_name(Some(123)).contains("does not know"));
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_hook_reads_surface_seconds_and_kind() {
        let made = parse_hook("bar:3, dock:1.5:gpu ,panel:2:browser,search:4:5");
        let wanted = [
            Made { label: "dock".into(), after: Duration::from_millis(1500), kind: GPU_EXITED },
            Made { label: "panel".into(), after: Duration::from_secs(2), kind: BROWSER_EXITED },
            Made { label: "bar".into(), after: Duration::from_secs(3), kind: RENDERER_EXITED },
            Made { label: "search".into(), after: Duration::from_secs(4), kind: SANDBOX_HELPER_EXITED },
        ];
        assert_eq!(made, wanted);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_hook_leaves_out_what_it_cannot_read() {
        assert!(parse_hook("").is_empty());
        assert!(parse_hook("bar").is_empty());
        assert!(parse_hook(":3").is_empty());
        assert!(parse_hook("bar:soon").is_empty());
        assert!(parse_hook("bar:-1").is_empty());
        assert!(parse_hook("bar:3:wobbly").is_empty());
        // A bad entry does not take the good ones with it.
        assert_eq!(parse_hook("bar:soon,dock:2").len(), 1);
    }

    #[cfg(debug_assertions)]
    #[test]
    fn the_hook_keeps_the_order_of_entries_due_together() {
        let made = parse_hook("dock:5,bar:5,panel:1");
        let labels: Vec<&str> = made.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(labels, ["panel", "dock", "bar"]);
    }
}
