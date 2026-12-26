//! Keeps an up-to-date picture of the other apps' windows.
//!
//! Windows tells us about changes through accessibility events (a window appeared, got a new
//! title, came to the front) and shell-hook messages (a window is flashing for attention). Both
//! arrive on the thread that asked for them, so the tracker lives on one thread with a message
//! loop and never needs a lock. Nothing is injected into other programs.
//!
//! Events only say "something about this window changed"; the tracker then looks at the window
//! itself. A slow full rescan corrects anything an event missed.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::mem::size_of;
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentProcessId;
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Shell::{IVirtualDesktopManager, VirtualDesktopManager};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, EVENT_OBJECT_CLOAKED, EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE,
    EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE, EVENT_OBJECT_SHOW, EVENT_OBJECT_UNCLOAKED,
    EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_MINIMIZEEND, EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MOVESIZEEND,
    EnumWindows, GA_ROOT, GA_ROOTOWNER, GW_OWNER, GWL_EXSTYLE, GWL_STYLE, GetAncestor, GetClassNameW,
    GetForegroundWindow, GetPropW, GetWindow, GetWindowLongPtrW, GetWindowRect, GetWindowTextLengthW, GetWindowTextW,
    GetWindowThreadProcessId, HSHELL_WINDOWACTIVATED, IsIconic, IsWindow, IsWindowVisible, IsZoomed, KillTimer,
    OBJID_WINDOW, RegisterClassExW, RegisterShellHookWindow, RegisterWindowMessageW, SetTimer, WINEVENT_OUTOFCONTEXT,
    WINEVENT_SKIPOWNPROCESS, WM_DISPLAYCHANGE, WM_TIMER, WNDCLASSEXW, WS_CHILD, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP,
};
use windows::core::{BOOL, Result, w};

use crate::apps::{self, Host, Identity, host_of};
use crate::displays;
use crate::geometry::PxRect;
use crate::switcher;
use crate::util::{from_wide, hwnd, hwnd_id};

/// A window is flashing for attention. Not in the bindings: `HSHELL_REDRAW | HSHELL_HIGHBIT`.
const HSHELL_FLASH: usize = 0x8006;
/// A window was activated while a full-screen app is in front.
const HSHELL_RUDEAPPACTIVATED: usize = 0x8004;

const TIMER_NOTIFY: usize = 1;
const TIMER_RESCAN: usize = 2;
/// Changes within this many milliseconds are reported together.
const NOTIFY_DELAY_MS: u32 = 40;
/// Two reports start at least this many milliseconds apart, so a window that renames itself
/// fifty times a second costs the dock ten updates a second and not fifty.
const NOTIFY_SPACING_MS: u64 = 100;
const RESCAN_MS: u32 = 4000;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppMeta {
    pub id: String,
    pub name: String,
    pub aumid: Option<String>,
    pub exe: Option<String>,
    pub elevated: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WindowSnapshot {
    pub id: isize,
    pub title: String,
    pub minimized: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppSnapshot {
    pub meta: AppMeta,
    /// One of its windows is asking for attention.
    pub attention: bool,
    /// In the order they first appeared.
    pub windows: Vec<WindowSnapshot>,
}

/// What is in front right now.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Front {
    /// The app window in front, or `None` when it is the desktop.
    pub window: Option<isize>,
    pub app_id: Option<String>,
    pub title: String,
    pub maximized: bool,
    /// The window covers its whole display, as games and video players do.
    pub fullscreen: bool,
}

/// The window that is nearest to the person on one display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Nearest {
    pub window: isize,
    /// The bounds of the display.
    pub display: PxRect,
    /// It has all of the display to itself, as games and video players do.
    pub fills: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    /// Apps with at least one window, in the order they first appeared.
    pub apps: Vec<AppSnapshot>,
    pub front: Front,
    /// For each display the window that is nearest there, if there is one. With a single display that is
    /// the window in front, and none while an ordinary window of ours is in front of it.
    pub nearest: Vec<Nearest>,
    /// The identifiers of the apps that are listed, the one used last first, as the App Switcher offers them. The app in front is
    /// the first. Kept here, one line in a list, and not by the page: the page only ever hears of the app in front.
    pub used: Vec<String>,
}

impl Snapshot {
    /// The displays that an app has to itself. The bar and the dock step aside there, and only there.
    pub fn covered(&self) -> Vec<PxRect> {
        self.nearest.iter().filter(|nearest| nearest.fills).map(|nearest| nearest.display).collect()
    }

    /// The window that is nearest on the display with these bounds.
    pub fn nearest_on(&self, display: PxRect) -> Option<isize> {
        self.nearest.iter().find(|nearest| nearest.display == display).map(|nearest| nearest.window)
    }

    /// The window handle for an id a page sent, but only if that window is in this snapshot.
    /// A page is a web page: a number it sends is not a window until the tracker has said so
    /// (the broadcast handle 0xFFFF, the taskbar, a window of another process all answer `None`).
    /// Our own windows are never in the snapshot, so a page cannot name them either.
    pub fn window(&self, id: i64) -> Option<isize> {
        let id = isize::try_from(id).ok()?;
        self.apps.iter().flat_map(|app| app.windows.iter()).any(|w| w.id == id).then_some(id)
    }
}

struct Tracked {
    title: String,
    app_id: String,
    pid: u32,
    minimized: bool,
    flashing: bool,
    /// Order of first appearance.
    seq: u64,
}

/// How long to wait before the next report, given how long ago the last one started. A lone
/// change is reported after [`NOTIFY_DELAY_MS`]; changes that keep coming are reported no more
/// often than every [`NOTIFY_SPACING_MS`].
fn notify_delay(since_last: Option<Duration>) -> u32 {
    let waited = since_last.map_or(NOTIFY_SPACING_MS, |d| d.as_millis().min(u128::from(NOTIFY_SPACING_MS)) as u64);
    (NOTIFY_SPACING_MS - waited).max(u64::from(NOTIFY_DELAY_MS)) as u32
}

/// Decides when the "report shortly" timer is started. A change starts it only if it is not
/// already running: restarting it on every change would mean that a window which keeps changing
/// (a terminal renaming itself, a title spinner) pushes the report away for as long as it goes
/// on, and nothing is reported at all.
#[derive(Default)]
struct Throttle {
    /// The timer is running, because we started it and it has not fired.
    armed: bool,
    /// When the last report was made.
    last: Option<Instant>,
}

impl Throttle {
    /// The delay to start the timer with, or `None` when it is already running.
    fn start_wanted(&self, now: Instant) -> Option<u32> {
        (!self.armed).then(|| notify_delay(self.last.map(|last| now.saturating_duration_since(last))))
    }

    /// Windows accepted the timer. Not to be called when `SetTimer` failed: a flag that says
    /// "running" for a timer that never started would stop all reports for good.
    fn started(&mut self) {
        self.armed = true;
    }

    /// The timer fired. To be called before the report is made, because making it calls out and
    /// a change that arrives meanwhile must be able to start the next timer.
    fn fired(&mut self, now: Instant) {
        self.armed = false;
        self.last = Some(now);
    }

    /// Forgets a timer that may have been lost, so the next change starts a new one.
    fn forget(&mut self) {
        self.armed = false;
    }
}

struct State {
    message_window: HWND,
    hooks: Vec<HWINEVENTHOOK>,
    shell_hook_message: u32,
    own_pid: u32,
    desktops: Option<IVirtualDesktopManager>,
    windows: HashMap<isize, Tracked>,
    apps: HashMap<String, AppMeta>,
    next_seq: u64,
    /// The app window in front, 0 for the desktop.
    front: isize,
    /// App identifiers, the one that was in front last first (`switcher::touch`). An app first met in a scan is put at the end,
    /// and the scan goes from front to back, so that the order at the start is that of the windows on the screen.
    used: Vec<String>,
    /// There was more than one display at the last report.
    several: bool,
    last: Snapshot,
    notify: Box<dyn Fn(&Snapshot)>,
    throttle: Throttle,
}

thread_local! {
    static STATE: RefCell<Option<State>> = const { RefCell::new(None) };
}

fn with_state<R>(f: impl FnOnce(&mut State) -> R) -> Option<R> {
    STATE.with(|cell| {
        // A second borrow would mean Windows called us back while we were already working; skip
        // that event rather than panic. The rescan picks up anything lost.
        let mut guard = cell.try_borrow_mut().ok()?;
        guard.as_mut().map(f)
    })
}

/// Owns the tracking on the thread that created it. Dropping it stops everything.
pub struct Tracker {
    // Ties the tracker to its thread: the state is thread-local.
    _not_send: std::marker::PhantomData<*const ()>,
}

impl Tracker {
    /// Starts tracking. Must be called on a thread that runs a message loop, with COM
    /// initialised. `notify` is called on that same thread whenever the picture changes.
    pub fn start(notify: impl Fn(&Snapshot) + 'static) -> Result<Tracker> {
        // SAFETY: standard window-class registration and window creation; the class name and
        // window procedure live for the whole program.
        let message_window = unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(window_proc),
                hInstance: instance.into(),
                lpszClassName: w!("WowOSTracker"),
                ..Default::default()
            };
            // Fails harmlessly if the class already exists from an earlier tracker.
            RegisterClassExW(&class);
            // A hidden top-level window: shell-hook messages are not delivered to message-only windows.
            CreateWindowExW(
                WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                w!("WowOSTracker"),
                w!(""),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )?
        };

        // SAFETY: plain calls; the hooks are removed in Drop.
        let (hooks, shell_hook_message, own_pid, desktops) = unsafe {
            let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            let hook = |min: u32, max: u32| SetWinEventHook(min, max, None, Some(on_event), 0, 0, flags);
            let hooks = vec![
                // Exact ranges. One range from foreground to minimise-end also delivered menus,
                // mouse capture, dialogs, scrolling and the task switcher, none of which is used.
                hook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND),
                hook(EVENT_SYSTEM_MOVESIZEEND, EVENT_SYSTEM_MOVESIZEEND),
                hook(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZEEND),
                // Create, destroy, show, hide.
                hook(EVENT_OBJECT_DESTROY, EVENT_OBJECT_HIDE),
                // Moved or resized (for "is it maximised"), and renamed.
                hook(EVENT_OBJECT_LOCATIONCHANGE, EVENT_OBJECT_NAMECHANGE),
                hook(EVENT_OBJECT_CLOAKED, EVENT_OBJECT_UNCLOAKED),
            ];
            let _ = RegisterShellHookWindow(message_window);
            let desktops: Option<IVirtualDesktopManager> = CoCreateInstance(&VirtualDesktopManager, None, CLSCTX_ALL).ok();
            (hooks, RegisterWindowMessageW(w!("SHELLHOOK")), GetCurrentProcessId(), desktops)
        };

        let mut state = State {
            message_window,
            hooks,
            shell_hook_message,
            own_pid,
            desktops,
            windows: HashMap::new(),
            apps: HashMap::new(),
            next_seq: 0,
            used: Vec::new(),
            front: 0,
            several: false,
            last: Snapshot::default(),
            notify: Box::new(notify),
            throttle: Throttle::default(),
        };
        state.rescan();
        // SAFETY: plain call.
        state.set_front(unsafe { GetForegroundWindow() });
        state.last = state.look();
        // SAFETY: the timer belongs to our own window and dies with it.
        unsafe { SetTimer(Some(message_window), TIMER_RESCAN, RESCAN_MS, None) };

        STATE.with(|cell| *cell.borrow_mut() = Some(state));
        Ok(Tracker { _not_send: std::marker::PhantomData })
    }

    /// The current picture.
    pub fn snapshot(&self) -> Snapshot {
        with_state(|s| s.last.clone()).unwrap_or_default()
    }

    /// Works out again which app each window belongs to, keeping their order. Call it after
    /// [`apps::set_known`] so that windows met earlier are regrouped.
    pub fn reidentify(&self) {
        with_state(|s| {
            let windows: Vec<isize> = s.windows.keys().copied().collect();
            s.apps.clear();
            for id in windows {
                let identity = apps::identify(hwnd(id));
                s.remember_app(&identity);
                if let Some(tracked) = s.windows.get_mut(&id) {
                    tracked.app_id = identity.id;
                    tracked.pid = identity.pid;
                }
            }
            // An app may have taken another identifier.
            s.settle_used();
            s.publish();
        });
    }
}

impl Drop for Tracker {
    fn drop(&mut self) {
        let state = STATE.with(|cell| cell.borrow_mut().take());
        if let Some(state) = state {
            // SAFETY: the hooks and the window were created by this tracker on this thread.
            unsafe {
                for hook in state.hooks {
                    let _ = UnhookWinEvent(hook);
                }
                let _ = DestroyWindow(state.message_window);
            }
        }
    }
}

unsafe extern "system" fn on_event(_hook: HWINEVENTHOOK, event: u32, window: HWND, object: i32, child: i32, _thread: u32, _time: u32) {
    // Only whole windows matter here, not the buttons, carets and cursors that also report.
    if object != OBJID_WINDOW.0 || child != 0 || window.0.is_null() {
        return;
    }
    with_state(|s| s.on_event(event, window));
}

unsafe extern "system" fn window_proc(window: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if message == WM_TIMER {
        with_state(|s| match wparam.0 {
            TIMER_NOTIFY => {
                // SAFETY: our own timer on our own window.
                let _ = unsafe { KillTimer(Some(s.message_window), TIMER_NOTIFY) };
                // Before reporting, not after: reporting calls out, and a change that arrives
                // meanwhile must be able to start the next timer.
                s.throttle.fired(Instant::now());
                s.publish();
            }
            TIMER_RESCAN => {
                // If the report timer was somehow lost, this is what repairs it: the rescan
                // reports again whatever it finds, and the last `changed()` below makes sure of it.
                s.throttle.forget();
                s.rescan();
                s.changed();
            }
            _ => {}
        });
        return LRESULT(0);
    }
    if message == WM_DISPLAYCHANGE {
        // A window can fill a display that has just got another size without having moved.
        with_state(State::changed);
    }
    let handled = with_state(|s| {
        if message != s.shell_hook_message {
            return false;
        }
        let target = hwnd(lparam.0);
        match wparam.0 {
            HSHELL_FLASH => s.flash(target),
            // Activation also arrives as an accessibility event; this covers apps that swallow it.
            n if n == HSHELL_WINDOWACTIVATED as usize || n == HSHELL_RUDEAPPACTIVATED => s.set_front(target),
            _ => {}
        }
        true
    });
    if handled == Some(true) {
        return LRESULT(0);
    }
    // SAFETY: forwarding the unmodified arguments of this call.
    unsafe { DefWindowProcW(window, message, wparam, lparam) }
}

unsafe extern "system" fn collect_windows(window: HWND, data: LPARAM) -> BOOL {
    // SAFETY: `data` is the Vec that `rescan` passes, alive for the whole enumeration.
    unsafe { (*(data.0 as *mut Vec<HWND>)).push(window) };
    true.into()
}

impl State {
    fn on_event(&mut self, event: u32, window: HWND) {
        let id = hwnd_id(window);
        match event {
            EVENT_SYSTEM_FOREGROUND => {
                self.refresh(window);
                self.set_front(window);
            }
            EVENT_OBJECT_DESTROY => {
                if self.windows.remove(&id).is_some() {
                    self.changed();
                }
            }
            EVENT_OBJECT_NAMECHANGE => {
                // Titles change often (a terminal, a music player); for a window we already
                // track, read just the title.
                if let Some(tracked) = self.windows.get_mut(&id) {
                    let title = window_title(window);
                    if tracked.title != title {
                        tracked.title = title;
                        self.changed();
                    }
                } else {
                    self.refresh(window);
                }
            }
            EVENT_OBJECT_LOCATIONCHANGE | EVENT_SYSTEM_MOVESIZEEND => {
                // A window without a title is listed only while it fills a display, so where it is decides whether it is one: the window in
                // front that is not listed yet may have just gone full screen, and one that is listed without a title may have left it.
                // SAFETY: plain query; null while no window is in front.
                let in_front = hwnd_id(unsafe { GetForegroundWindow() }) == id;
                let untitled = self.windows.get(&id).is_some_and(|tracked| tracked.title.is_empty());
                if untitled || (in_front && !self.windows.contains_key(&id)) {
                    self.refresh(window);
                }
                // With one display, position only matters for the window in front: is it maximised or
                // full screen? With several, an app can have one to itself while the person works on
                // another.
                if id == self.front || (self.several && self.windows.contains_key(&id)) {
                    self.changed();
                }
            }
            EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_CLOAKED | EVENT_OBJECT_UNCLOAKED
            | EVENT_SYSTEM_MINIMIZESTART | EVENT_SYSTEM_MINIMIZEEND => self.refresh(window),
            _ => {}
        }
    }

    /// Looks at one window and adds, updates or forgets it.
    fn refresh(&mut self, window: HWND) {
        let id = hwnd_id(window);
        if !self.eligible(window) {
            if self.windows.remove(&id).is_some() {
                if self.front == id {
                    self.front = 0;
                }
                self.changed();
            }
            return;
        }
        let title = window_title(window);
        // SAFETY: plain call; a stale handle answers false.
        let minimized = unsafe { IsIconic(window) }.as_bool();
        if let Some(tracked) = self.windows.get_mut(&id) {
            if tracked.title != title || tracked.minimized != minimized {
                tracked.title = title;
                tracked.minimized = minimized;
                self.changed();
            }
            return;
        }
        let identity = apps::identify(window);
        self.remember_app(&identity);
        if !self.used.contains(&identity.id) {
            self.used.push(identity.id.clone());
        }
        self.next_seq += 1;
        self.windows.insert(
            id,
            Tracked { title, app_id: identity.id, pid: identity.pid, minimized, flashing: false, seq: self.next_seq },
        );
        self.changed();
    }

    fn remember_app(&mut self, identity: &Identity) {
        if self.apps.contains_key(&identity.id) {
            return;
        }
        let name = apps::display_name(identity.aumid.as_deref(), identity.exe.as_deref())
            .unwrap_or_else(|| "App".to_string());
        self.apps.insert(
            identity.id.clone(),
            AppMeta {
                id: identity.id.clone(),
                name,
                aumid: identity.aumid.clone(),
                exe: identity.exe.clone(),
                elevated: identity.elevated,
            },
        );
    }

    /// Goes through every top-level window, and forgets the ones that are gone.
    fn rescan(&mut self) {
        let mut found: Vec<HWND> = Vec::new();
        // SAFETY: the callback only runs during this call and `found` outlives it.
        let _ = unsafe { EnumWindows(Some(collect_windows), LPARAM(&mut found as *mut _ as isize)) };
        for window in &found {
            self.refresh(*window);
        }
        let before = self.windows.len();
        // SAFETY: plain call; a stale handle answers false.
        self.windows.retain(|id, _| unsafe { IsWindow(Some(hwnd(*id))) }.as_bool());
        if self.windows.len() != before {
            self.changed();
        }
        // Windows hands out new handles when old ones die, so an app with no windows left for a
        // while is dropped; its name is looked up again if it comes back.
        let in_use: std::collections::HashSet<&String> = self.windows.values().map(|w| &w.app_id).collect();
        self.apps.retain(|id, _| in_use.contains(id));
        self.settle_used();
    }

    /// Brings the order of use in step with the apps there are: those that are gone leave it, and those that are new follow the others,
    /// the oldest window first.
    fn settle_used(&mut self) {
        self.used.retain(|id| self.apps.contains_key(id));
        let mut oldest: Vec<(u64, &String)> = self.windows.values().map(|window| (window.seq, &window.app_id)).collect();
        oldest.sort();
        for (_, id) in oldest {
            if !self.used.contains(id) {
                self.used.push(id.clone());
            }
        }
    }

    /// Decides what "in front" means when Windows says that `window` is: which of the windows we list,
    /// 0 for the desktop, or `None` when that changes nothing.
    fn front_for(&self, window: HWND) -> Option<isize> {
        let id = hwnd_id(window);
        if window.is_invalid() {
            // Nothing is in front for a moment while one window hands over to another.
            None
        } else if self.windows.contains_key(&id) {
            Some(id)
        } else {
            // A dialog or tool window: it stands for the app window that owns it.
            // SAFETY: plain calls; stale handles answer null or 0.
            let owner = hwnd_id(unsafe { GetAncestor(window, GA_ROOTOWNER) });
            let mut pid = 0u32;
            unsafe { GetWindowThreadProcessId(window, Some(&mut pid)) };
            if self.windows.contains_key(&owner) {
                Some(owner)
            } else if is_desktop(window) {
                Some(0)
            } else if pid == self.own_pid {
                // One of our own windows took the keyboard. The app behind it is still "in front".
                None
            } else {
                // Another window of an app we know, or system interface such as the Start menu
                // or the task switcher: the first maps to its app, the second changes nothing.
                stands_for(&self.windows, &self.apps, pid)
            }
        }
    }

    fn take_front(&mut self, window: HWND) {
        let Some(front) = self.front_for(window) else { return };
        if let Some(tracked) = self.windows.get_mut(&front) {
            tracked.flashing = false;
        }
        self.front = front;
        if let Some(tracked) = self.windows.get(&front) {
            switcher::touch(&mut self.used, &tracked.app_id);
        }
    }

    /// Windows says that a window has come to the front.
    fn set_front(&mut self, window: HWND) {
        self.take_front(window);
        // Also when the app in front is the same: Settings coming to the front decides whether an app
        // that has the whole display still counts as having it (see `own_window_in_front`).
        self.changed();
    }

    fn flash(&mut self, window: HWND) {
        let id = hwnd_id(window);
        if id == self.front {
            return;
        }
        if let Some(tracked) = self.windows.get_mut(&id) {
            if !tracked.flashing {
                tracked.flashing = true;
                self.changed();
            }
        }
    }

    /// Something changed: report it shortly, together with whatever else changes meanwhile.
    /// The timer is started once and left alone until it fires, so changes that never stop
    /// cannot keep pushing the report away.
    fn changed(&mut self) {
        let Some(delay) = self.throttle.start_wanted(Instant::now()) else { return };
        // SAFETY: setting a timer on our own window.
        if unsafe { SetTimer(Some(self.message_window), TIMER_NOTIFY, delay, None) } != 0 {
            self.throttle.started();
        }
    }

    fn publish(&mut self) {
        // SAFETY: plain query; null while no window is in front.
        self.report(unsafe { GetForegroundWindow() });
    }

    /// Reports what changed, with `in_front` as the window that is in front now. That is asked for with
    /// every report and not only taken from the events: Windows says once that a window came to the
    /// front, and for the window of an app that is just starting this is often before it has a title
    /// or can be seen, so before it counts as a window here. Nothing more is said when it does.
    fn report(&mut self, in_front: HWND) {
        self.take_front(in_front);
        let snapshot = self.look();
        if snapshot != self.last {
            self.last = snapshot;
            (self.notify)(&self.last);
        }
    }

    /// The picture as it is now, on the displays as they are now.
    fn look(&mut self) -> Snapshot {
        let displays: Vec<PxRect> = displays::all().iter().map(|display| display.bounds).collect();
        self.several = displays.len() > 1;
        self.snapshot(&displays)
    }

    fn snapshot(&self, displays: &[PxRect]) -> Snapshot {
        let mut order: Vec<(&isize, &Tracked)> = self.windows.iter().collect();
        order.sort_by_key(|(_, w)| w.seq);

        let mut apps: Vec<AppSnapshot> = Vec::new();
        for (id, window) in order {
            let Some(meta) = self.apps.get(&window.app_id) else { continue };
            let entry = WindowSnapshot { id: *id, title: title_or_name(&window.title, &meta.name), minimized: window.minimized };
            match apps.iter_mut().find(|a| a.meta.id == window.app_id) {
                Some(app) => {
                    app.attention |= window.flashing;
                    app.windows.push(entry);
                }
                None => apps.push(AppSnapshot { meta: meta.clone(), attention: window.flashing, windows: vec![entry] }),
            }
        }

        let nearest = self.nearest(displays);
        let front = match self.windows.get(&self.front) {
            Some(tracked) => Front {
                window: Some(self.front),
                app_id: Some(tracked.app_id.clone()),
                title: title_or_name(&tracked.title, self.apps.get(&tracked.app_id).map_or("", |meta| meta.name.as_str())),
                // SAFETY: plain call; a stale handle answers false.
                maximized: unsafe { IsZoomed(hwnd(self.front)) }.as_bool(),
                fullscreen: nearest.iter().any(|nearest| nearest.window == self.front && nearest.fills),
            },
            None => Front::default(),
        };
        Snapshot { apps, front, nearest, used: self.used.clone() }
    }

    /// The window that is nearest on each display.
    fn nearest(&self, displays: &[PxRect]) -> Vec<Nearest> {
        // The menu bar still names the app behind Settings, but someone who has Settings open over a
        // full-screen app wants to see the bar and the dock change.
        // SAFETY: plain query; null while no window is in front.
        let ours_in_front = self.is_ordinary_window_of_ours(unsafe { GetForegroundWindow() });
        let front = (self.windows.contains_key(&self.front) && !ours_in_front)
            .then(|| Layer { window: self.front, place: place_of(hwnd(self.front)), kept_above: false, may_fill: true });
        nearest(displays, front, || self.layers(displays), &self.last.nearest)
    }

    fn is_ordinary_window_of_ours(&self, window: HWND) -> bool {
        is_ordinary_window_of(window, self.own_pid)
    }

    /// The windows on the screen that a person would call one, from front to back. With the desktop shown
    /// (Windows then puts it in front of the windows) those behind it are left out.
    fn layers(&self, displays: &[PxRect]) -> Vec<Layer> {
        let mut found: Vec<HWND> = Vec::new();
        // SAFETY: the callback only runs during this call and `found` outlives it. Windows goes from front
        // to back.
        let _ = unsafe { EnumWindows(Some(collect_windows), LPARAM(&mut found as *mut _ as isize)) };
        let mut layers = Vec::new();
        for window in found {
            // SAFETY: plain queries; every one of them tolerates a window that has just gone away.
            unsafe {
                if !IsWindowVisible(window).as_bool() || IsIconic(window).as_bool() {
                    continue;
                }
                let ours = self.is_ordinary_window_of_ours(window);
                if !ours && !self.windows.contains_key(&hwnd_id(window)) {
                    if is_desktop(window) && displays.iter().any(|display| place_of(window).covers(display, 0)) {
                        break;
                    }
                    continue;
                }
                let ex = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
                // One on another virtual desktop is not on the screen, and one that lets the pointer through
                // is laid over the others by a program that shows something on top of them.
                if is_cloaked(window) || ex & WS_EX_TRANSPARENT.0 != 0 {
                    continue;
                }
                layers.push(Layer {
                    window: hwnd_id(window),
                    place: place_of(window),
                    kept_above: ex & WS_EX_TOPMOST.0 != 0,
                    // With this a program tells Windows that a window as large as the display is not a
                    // full-screen one, for which the taskbar would have to go.
                    may_fill: !ours && GetPropW(window, w!("NonRudeHWND")).0.is_null(),
                });
            }
        }
        layers
    }

    /// Whether a window is one a person would call "an open window": the rules the taskbar uses,
    /// as far as they are known.
    fn eligible(&self, window: HWND) -> bool {
        // SAFETY: plain queries; every one of them tolerates a window that has just gone away.
        unsafe {
            if !IsWindowVisible(window).as_bool() || GetAncestor(window, GA_ROOT) != window {
                return false;
            }
            let mut pid = 0u32;
            GetWindowThreadProcessId(window, Some(&mut pid));
            if pid == self.own_pid {
                return false;
            }
            let style = GetWindowLongPtrW(window, GWL_STYLE) as u32;
            let ex = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
            let app_window = ex & WS_EX_APPWINDOW.0 != 0;
            if style & WS_CHILD.0 != 0 {
                return false;
            }
            if !app_window {
                // Tool windows, windows that refuse activation and windows owned by another
                // window (dialogs, palettes) do not get their own place.
                if ex & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0) != 0 {
                    return false;
                }
                if GetWindow(window, GW_OWNER).is_ok_and(|owner| !owner.0.is_null()) {
                    return false;
                }
            }
            // An app can ask to be left off the taskbar.
            if !GetPropW(window, w!("ITaskList_Deleted")).0.is_null() {
                return false;
            }
            let title_len = GetWindowTextLengthW(window);
            // Only a window without a title has to be weighed against the displays, which costs a call to ask for them.
            if title_len == 0 && !lists_without_title(title_len, place_of(window), &displays::all().iter().map(|d| d.bounds).collect::<Vec<_>>()) {
                return false;
            }
            let class = window_class(window);
            if matches!(
                class.as_str(),
                "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "Windows.UI.Core.CoreWindow"
                    | "Windows.Internal.Shell.TabProxyWindow" | "XamlExplorerHostIslandWindow"
                    | "TopLevelWindowForOverflowXamlIsland"
            ) {
                return false;
            }
            // One that is not drawn is either a window on another virtual desktop, which still
            // counts, or a leftover frame of a suspended app.
            if is_cloaked(window) {
                let elsewhere = self
                    .desktops
                    .as_ref()
                    .and_then(|d| d.IsWindowOnCurrentVirtualDesktop(window).ok())
                    .is_some_and(|here| !here.as_bool());
                if !elsewhere {
                    return false;
                }
            }
            true
        }
    }
}

/// Whether a window is an ordinary one of the program `pid`. Asked of ourselves that is Settings: our panels and overlays are tool windows,
/// which come and go over a full-screen app without bringing the bar and the dock with them.
fn is_ordinary_window_of(window: HWND, pid: u32) -> bool {
    // SAFETY: plain queries; a null or stale handle answers 0.
    unsafe {
        let mut owner = 0u32;
        GetWindowThreadProcessId(window, Some(&mut owner));
        owner == pid && GetWindowLongPtrW(window, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW.0 == 0
    }
}

/// The window that has the keyboard at this moment, 0 when none has, and whether it is an ordinary window of our own. A report can be a
/// moment behind this, and leaves the app behind our own windows in front.
pub fn in_front_now() -> (isize, bool) {
    // SAFETY: plain queries; null while no window is in front.
    let (window, own_pid) = unsafe { (GetForegroundWindow(), GetCurrentProcessId()) };
    (hwnd_id(window), is_ordinary_window_of(window, own_pid))
}

fn window_title(window: HWND) -> String {
    let mut buffer = [0u16; 512];
    // SAFETY: the buffer is as long as the slice says.
    let len = unsafe { GetWindowTextW(window, &mut buffer) }.max(0) as usize;
    String::from_utf16_lossy(&buffer[..len.min(buffer.len())])
}

pub(crate) fn window_class(window: HWND) -> String {
    let mut buffer = [0u16; 256];
    // SAFETY: the buffer is as long as the slice says.
    let len = unsafe { GetClassNameW(window, &mut buffer) }.max(0) as usize;
    from_wide(&buffer[..len.min(buffer.len())])
}

/// The desktop itself: the window that holds the icons, or the wallpaper window behind them.
fn is_desktop(window: HWND) -> bool {
    matches!(window_class(window).as_str(), "Progman" | "WorkerW")
}

/// Whether a window exists but is not drawn ("cloaked").
fn is_cloaked(window: HWND) -> bool {
    let mut cloaked = 0u32;
    // SAFETY: the pointer is to a value of the size that is passed; a stale handle fails and leaves it 0.
    let _ = unsafe { DwmGetWindowAttribute(window, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut c_void, 4) };
    cloaked != 0
}

/// Where a window is; an empty rectangle when it has gone.
fn place_of(window: HWND) -> PxRect {
    let mut rect = RECT::default();
    // SAFETY: `rect` is valid for the call.
    match unsafe { GetWindowRect(window, &mut rect) } {
        Ok(()) => rect.into(),
        Err(_) => PxRect::default(),
    }
}

/// A window, as far as it matters to the question what is nearest on a display.
#[derive(Clone, Copy, Debug)]
struct Layer {
    window: isize,
    place: PxRect,
    /// It is kept above all the others, as a small player or a clock is.
    kept_above: bool,
    /// It can be a full-screen one.
    may_fill: bool,
}

/// The nearest window on each display, and whether it has the display to itself. `front` is the app window
/// in front, unless an ordinary window of ours is in front of it; `layers` gives the windows on the screen
/// from front to back, and is asked only where there are several displays; `before` is the last answer to
/// this question.
///
/// The window in front speaks for the display it is on, and with one display that is all there is to it.
/// On another display it is the nearest window there: a film goes on having its display to itself while
/// the person writes on the next one, until something is opened on top of it. What is kept above all
/// others is passed over: a small player on top of a game does not make it less of a full-screen one.
fn nearest(displays: &[PxRect], front: Option<Layer>, layers: impl FnOnce() -> Vec<Layer>, before: &[Nearest]) -> Vec<Nearest> {
    let one = displays.len() == 1;
    let fills = |layer: &Layer, display: PxRect| {
        // The one display may have changed its size since.
        let was = before.iter().any(|last| last.fills && last.window == layer.window && (one || last.display == display));
        layer.may_fill && whole_display(layer.place, display, was)
    };
    let mut found: Vec<Option<Layer>> = vec![None; displays.len()];
    if one {
        found[0] = front;
    } else if !displays.is_empty() {
        let decided = front.and_then(|layer| Some((displays::holding(displays, layer.place)?, layer)));
        for layer in layers() {
            let Some(index) = displays::holding(displays, layer.place) else { continue };
            if found[index].is_none() && (!layer.kept_above || fills(&layer, displays[index])) {
                found[index] = Some(layer);
            }
        }
        if let Some((index, layer)) = decided {
            found[index] = Some(layer);
        }
    }
    let there = |(display, layer): (&PxRect, Option<Layer>)| {
        layer.map(|layer| Nearest { window: layer.window, display: *display, fills: fills(&layer, *display) })
    };
    displays.iter().zip(found).filter_map(there).collect()
}

/// Whether a window that is otherwise one a person would call open is listed: it has a title, or it fills a whole display. A game or a video
/// player in full screen often sets no title at all, and a window that is not listed does not count as having the display to itself, so
/// the menu bar and the dock would stay over it. Windows without a title that fill no display are the many frames, helpers and hidden
/// windows that programs keep, which are left out of every list.
fn lists_without_title(title_len: i32, place: PxRect, displays: &[PxRect]) -> bool {
    title_len > 0 || displays.iter().any(|display| whole_display(place, *display, false))
}

/// What a window is called in a list: its title, or the name of its app for one that has none (a game in full screen), so that no list has a
/// blank line in it.
fn title_or_name(title: &str, app: &str) -> String {
    if title.is_empty() { app.to_owned() } else { title.to_owned() }
}

/// Whether a window rectangle fills a display rectangle edge to edge: it reaches every edge and
/// overhangs by at most a pixel. A maximised window overhangs the work area by its hidden border
/// but, with a bar reserving space, does not reach every edge of the display. A full-screen one does.
///
/// A window that filled the display before (`was`) still does when it is one pixel short. Chromium, and
/// so most browsers and many apps, takes one pixel off a full-screen window for as long as another window
/// has the keyboard, so that Windows lets the taskbar show. Without this, opening Search over
/// a video would bring the bar and the dock up with it, and take them away again afterwards.
fn whole_display(window: PxRect, display: PxRect, was: bool) -> bool {
    window.covers(&display, i32::from(was)) && display.covers(&window, 1)
}

/// Which tracked window stands for an untracked window of process `pid`: the oldest window of
/// that process. `None` when the process serves several apps, or is the shell, the Store frame
/// host or Windows itself, where the process id says nothing about which app was meant (the
/// taskbar belongs to the shell's process, and every Store app's frame to one shared host).
fn stands_for(windows: &HashMap<isize, Tracked>, apps: &HashMap<String, AppMeta>, pid: u32) -> Option<isize> {
    let mut oldest: Option<(isize, &Tracked)> = None;
    for (id, window) in windows.iter().filter(|(_, w)| w.pid == pid) {
        match oldest {
            Some((_, first)) if first.app_id != window.app_id => return None,
            Some((_, first)) if first.seq <= window.seq => {}
            _ => oldest = Some((*id, window)),
        }
    }
    let (id, first) = oldest?;
    let exe = apps.get(&first.app_id).and_then(|meta| meta.exe.as_deref());
    if exe.is_some_and(|exe| host_of(exe) != Host::No) {
        return None;
    }
    Some(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, exe: Option<&str>) -> AppMeta {
        AppMeta { id: id.to_string(), name: id.to_string(), aumid: None, exe: exe.map(str::to_string), elevated: false }
    }

    fn tracked(app_id: &str, pid: u32, seq: u64) -> Tracked {
        Tracked { title: String::new(), app_id: app_id.to_string(), pid, minimized: false, flashing: false, seq }
    }

    fn apps_of(list: &[AppMeta]) -> HashMap<String, AppMeta> {
        list.iter().map(|a| (a.id.clone(), a.clone())).collect()
    }

    // A window without a title ------------------------------------------------------------------

    #[test]
    fn a_window_without_a_title_is_listed_when_it_fills_a_display_and_not_else() {
        let (one, other) = (PxRect::new(0, 0, 1920, 1200), PxRect::new(1920, 0, 4480, 1440));
        let displays = [one, other];
        // With a title, wherever it is.
        assert!(lists_without_title(5, PxRect::new(100, 100, 400, 300), &displays));
        // Without one: only a window that has a display to itself, on either of them, as a game in full screen has.
        assert!(lists_without_title(0, one, &displays));
        assert!(lists_without_title(0, other, &displays));
        assert!(lists_without_title(0, PxRect::new(-1, -1, 1921, 1201), &displays), "a window may overhang by a pixel");
        assert!(!lists_without_title(0, PxRect::new(-8, -8, 1928, 1208), &displays), "but not by the border of a maximised one");
        assert!(!lists_without_title(0, PxRect::new(0, 0, 1920, 1160), &displays), "a maximised window is short of the whole display");
        assert!(!lists_without_title(0, PxRect::new(100, 100, 400, 300), &displays), "a frame or a helper");
        assert!(!lists_without_title(0, PxRect::new(0, 0, 1920, 1200 + 40), &displays), "one that reaches over a display and beyond it");
        assert!(!lists_without_title(0, PxRect::default(), &displays), "a window that has gone away");
        assert!(!lists_without_title(0, one, &[]), "with no display to measure by");
    }

    #[test]
    fn a_window_without_a_title_is_called_by_the_name_of_its_app() {
        assert_eq!(title_or_name("Notes - draft", "Notes"), "Notes - draft");
        assert_eq!(title_or_name("", "Notes"), "Notes");
        let (mut state, _) = state_with(vec![(424_242, tracked("old", 11, 1))], 424_242);
        let snapshot = state.look();
        assert_eq!(snapshot.apps[0].windows[0].title, "old", "the name that the app is known by");
        assert_eq!(snapshot.front.title, "old");
        state.windows.get_mut(&424_242).unwrap().title = "A title".into();
        assert_eq!(state.look().apps[0].windows[0].title, "A title");
    }

    // The window in front ------------------------------------------------------------------------

    /// A tracker's state that watches nothing, with these windows, and what it reports. The numbers are of
    /// windows that do not exist, about which Windows answers every question with nothing.
    fn state_with(windows: Vec<(isize, Tracked)>, front: isize) -> (State, std::rc::Rc<RefCell<Vec<Snapshot>>>) {
        let told = std::rc::Rc::new(RefCell::new(Vec::new()));
        let tell = told.clone();
        let state = State {
            message_window: HWND::default(),
            hooks: Vec::new(),
            shell_hook_message: 0,
            own_pid: 1,
            desktops: None,
            windows: windows.into_iter().collect(),
            apps: apps_of(&[app("old", None), app("new", None)]),
            next_seq: 9,
            used: Vec::new(),
            front,
            several: false,
            last: Snapshot::default(),
            notify: Box::new(move |snapshot: &Snapshot| tell.borrow_mut().push(snapshot.clone())),
            throttle: Throttle::default(),
        };
        (state, told)
    }

    #[test]
    fn an_app_that_came_to_the_front_before_its_window_counted_is_in_front_once_it_does() {
        let (old, new) = (424_242, 999_999_999);
        let (mut state, told) = state_with(vec![(old, tracked("old", 11, 1))], old);
        let named = || told.borrow().last().and_then(|snapshot| snapshot.front.app_id.clone());
        state.report(hwnd(old));
        assert_eq!(named().as_deref(), Some("old"));
        // Windows says that the new window is in front. It has no title yet, so it is not listed.
        state.report(hwnd(new));
        assert_eq!((state.front, named().as_deref()), (old, Some("old")));
        // Now it is, and nothing more is said about the front.
        state.windows.insert(new, tracked("new", 12, 2));
        state.report(hwnd(new));
        assert_eq!((state.front, named().as_deref()), (new, Some("new")));
        assert_eq!(told.borrow().len(), 2, "a report that changes nothing is not made");
    }

    #[test]
    fn the_apps_are_listed_by_last_use_with_the_one_in_front_first() {
        let (a, b, c) = (424_242, 424_243, 424_244);
        let windows = vec![(a, tracked("old", 11, 1)), (b, tracked("new", 12, 2)), (c, tracked("third", 13, 3))];
        let (mut state, told) = state_with(windows, a);
        state.apps.insert("third".into(), app("third", None));
        // As a first scan finds them, from front to back.
        state.used = vec!["old".into(), "new".into(), "third".into()];
        let used = || told.borrow().last().map(|snapshot| snapshot.used.clone()).unwrap();
        state.report(hwnd(c));
        assert_eq!(used(), ["third", "old", "new"]);
        state.report(hwnd(b));
        assert_eq!(used(), ["new", "third", "old"]);
        // A window of an app that is already in front changes nothing, and the desktop is nobody's.
        state.report(hwnd(b));
        state.report(HWND::default());
        assert_eq!(used(), ["new", "third", "old"]);
        state.report(hwnd(a));
        assert_eq!(used(), ["old", "new", "third"]);
    }

    #[test]
    fn apps_that_are_gone_leave_the_order_of_use_and_new_ones_follow_the_others_oldest_window_first() {
        let windows = vec![(424_242, tracked("old", 11, 1)), (424_243, tracked("late", 13, 3)), (424_244, tracked("early", 12, 2))];
        let (mut state, _) = state_with(windows, 424_242);
        state.apps = apps_of(&[app("old", None), app("early", None), app("late", None)]);
        state.used = vec!["gone".into(), "old".into()];
        state.settle_used();
        assert_eq!(state.used, ["old", "early", "late"]);
    }

    #[test]
    fn nothing_in_front_for_a_moment_changes_nothing_and_the_app_in_front_stops_asking_for_attention() {
        let id = 424_242;
        let (mut state, _) = state_with(vec![(id, Tracked { flashing: true, ..tracked("old", 11, 1) })], 0);
        state.report(HWND::default());
        assert_eq!(state.front, 0);
        assert!(state.windows[&id].flashing);
        state.report(hwnd(id));
        assert_eq!(state.front, id);
        assert!(!state.windows[&id].flashing);
        state.report(HWND::default());
        assert_eq!(state.front, id);
    }

    // The window that stands for an untracked window of a process --------------------------------

    #[test]
    fn an_untracked_window_stands_for_the_oldest_window_of_its_one_app() {
        let windows = HashMap::from([(10, tracked("notes", 7, 3)), (11, tracked("notes", 7, 1)), (12, tracked("notes", 7, 2))]);
        let apps = apps_of(&[app("notes", Some(r"C:\Apps\notes.exe"))]);
        assert_eq!(stands_for(&windows, &apps, 7), Some(11));
    }

    #[test]
    fn a_process_with_two_apps_in_it_stands_for_none() {
        let windows = HashMap::from([(10, tracked("one", 7, 1)), (11, tracked("two", 7, 2))]);
        let apps = apps_of(&[app("one", Some(r"C:\Apps\runner.exe")), app("two", Some(r"C:\Apps\runner.exe"))]);
        assert_eq!(stands_for(&windows, &apps, 7), None);
    }

    #[test]
    fn the_shell_the_frame_host_and_windows_stand_for_none() {
        for exe in [
            r"C:\Windows\explorer.exe",
            r"C:\WINDOWS\EXPLORER.EXE",
            r"C:\Windows\System32\ApplicationFrameHost.exe",
            r"C:\Windows\System32\svchost.exe",
        ] {
            let windows = HashMap::from([(10, tracked("shell", 7, 1))]);
            let apps = apps_of(&[app("shell", Some(exe))]);
            assert_eq!(stands_for(&windows, &apps, 7), None, "{exe}");
        }
    }

    #[test]
    fn a_process_without_windows_stands_for_none() {
        let windows = HashMap::from([(10, tracked("notes", 7, 1))]);
        let apps = apps_of(&[app("notes", Some(r"C:\Apps\notes.exe"))]);
        assert_eq!(stands_for(&windows, &apps, 8), None);
        assert_eq!(stands_for(&HashMap::new(), &HashMap::new(), 7), None);
    }

    #[test]
    fn a_program_whose_file_is_unknown_still_stands_for_its_oldest_window() {
        // Nothing says it is a host, and every window of the process belongs to one app.
        let windows = HashMap::from([(10, tracked("pid:7", 7, 2)), (11, tracked("pid:7", 7, 1))]);
        let apps = apps_of(&[app("pid:7", None)]);
        assert_eq!(stands_for(&windows, &apps, 7), Some(11));
        assert_eq!(stands_for(&windows, &HashMap::new(), 7), Some(11));
    }

    // Which windows a page may name ---------------------------------------------------------------

    fn snapshot_with(ids: &[isize]) -> Snapshot {
        let windows = ids.iter().map(|id| WindowSnapshot { id: *id, title: String::new(), minimized: false }).collect();
        Snapshot { apps: vec![AppSnapshot { meta: app("notes", None), attention: false, windows }], ..Snapshot::default() }
    }

    #[test]
    fn a_page_may_only_name_a_window_that_is_in_the_snapshot() {
        let snapshot = Snapshot {
            apps: vec![
                AppSnapshot {
                    meta: app("one", None),
                    attention: false,
                    windows: vec![WindowSnapshot { id: 0x1234, title: String::new(), minimized: false }],
                },
                AppSnapshot {
                    meta: app("two", None),
                    attention: false,
                    windows: vec![WindowSnapshot { id: 0x5678, title: String::new(), minimized: true }],
                },
            ],
            ..Snapshot::default()
        };
        assert_eq!(snapshot.window(0x1234), Some(0x1234));
        assert_eq!(snapshot.window(0x5678), Some(0x5678));
        assert_eq!(snapshot.window(0x1235), None);
        // The broadcast handle, nothing at all, and numbers no handle could be.
        assert_eq!(snapshot.window(65535), None);
        assert_eq!(snapshot.window(0), None);
        assert_eq!(snapshot.window(-1), None);
        assert_eq!(snapshot.window(i64::MAX), None);
        assert_eq!(snapshot.window(i64::MIN), None);
    }

    #[test]
    fn an_empty_snapshot_names_no_window() {
        assert_eq!(Snapshot::default().window(0x1234), None);
        assert_eq!(snapshot_with(&[]).window(65535), None);
        assert_eq!(snapshot_with(&[65535]).window(65535), Some(65535));
    }

    // Full screen ---------------------------------------------------------------------------------

    #[test]
    fn a_window_fills_a_display_when_it_reaches_every_edge_and_overhangs_by_a_pixel_at_most() {
        let display = PxRect::new(0, 0, 1920, 1200);
        for was in [false, true] {
            assert!(whole_display(PxRect::new(0, 0, 1920, 1200), display, was));
            assert!(whole_display(PxRect::new(-1, -1, 1921, 1201), display, was));
            assert!(!whole_display(PxRect::new(-2, 0, 1920, 1200), display, was));
            assert!(!whole_display(PxRect::new(0, 0, 1922, 1200), display, was));
            // Maximised under a bar: it stops short of the edge.
            assert!(!whole_display(PxRect::new(0, 35, 1920, 1140), display, was));
        }
    }

    #[test]
    fn a_window_that_filled_the_display_still_does_when_it_gives_up_a_pixel() {
        let display = PxRect::new(0, 0, 1920, 1200);
        // What a browser does to its full-screen window while another window has the keyboard.
        let shy = PxRect::new(0, 0, 1920, 1199);
        assert!(whole_display(shy, display, true));
        assert!(!whole_display(shy, display, false), "a window that was never full screen does not become it by nearly being so");
        assert!(!whole_display(PxRect::new(0, 0, 1920, 1198), display, true));
        assert!(!whole_display(PxRect::new(100, 100, 1500, 900), display, true), "it left full screen");
    }

    #[test]
    fn a_window_on_another_display_does_not_fill_this_one() {
        let primary = PxRect::new(0, 0, 1920, 1200);
        for was in [false, true] {
            assert!(!whole_display(PxRect::new(1920, 0, 3840, 1200), primary, was));
            assert!(!whole_display(PxRect::new(-1920, 0, 0, 1200), primary, was));
            // Spanning both displays: it covers this one but overhangs far more than a pixel.
            assert!(!whole_display(PxRect::new(0, 0, 3840, 1200), primary, was));
        }
    }

    // Which app has which display to itself -------------------------------------------------------

    const ONE: PxRect = PxRect::new(0, 0, 1920, 1200);
    const TWO: PxRect = PxRect::new(1920, 0, 4480, 1440);

    fn layer(window: isize, place: PxRect) -> Layer {
        Layer { window, place, kept_above: false, may_fill: true }
    }

    fn filling(window: isize, display: PxRect) -> Nearest {
        Nearest { window, display, fills: true }
    }

    /// The displays that are covered, and by which window.
    fn covered(displays: &[PxRect], front: Option<Layer>, layers: &[Layer], before: &[Nearest]) -> Vec<(isize, PxRect)> {
        nearest(displays, front, || layers.to_vec(), before).iter().filter(|n| n.fills).map(|n| (n.window, n.display)).collect()
    }

    #[test]
    fn with_one_display_the_window_in_front_decides_and_no_other_is_looked_at() {
        let film = layer(7, ONE);
        let asked = std::cell::Cell::new(false);
        let answer = |front: Option<Layer>, before: &[Nearest]| {
            nearest(
                &[ONE],
                front,
                || {
                    asked.set(true);
                    vec![film]
                },
                before,
            )
        };
        assert_eq!(answer(Some(film), &[]), [filling(7, ONE)]);
        // Another app in front, or the desktop, or Settings: a full-screen window behind it does not count.
        let notes = Nearest { window: 8, display: ONE, fills: false };
        assert_eq!(answer(Some(layer(8, PxRect::new(100, 100, 900, 700))), &[]), [notes]);
        assert!(answer(None, &[]).is_empty());
        assert!(!asked.get(), "the other windows are not even asked about");
        // A browser gives up a pixel while Search has the keyboard, also when the display changed its size.
        let shy = layer(7, PxRect::new(0, 0, 1920, 1199));
        let fills = |before: &[Nearest]| answer(Some(shy), before)[0].fills;
        assert!(!fills(&[]));
        assert!(!fills(&[Nearest { fills: false, ..filling(7, ONE) }]), "it was the nearest one, but not full screen");
        for display in [ONE, TWO] {
            assert!(fills(&[filling(7, display)]));
        }
    }

    #[test]
    fn the_nearest_window_of_each_display_is_known_whether_it_fills_it_or_not() {
        let film = layer(7, TWO);
        let notes = layer(8, PxRect::new(100, 100, 900, 700));
        let mail = layer(9, PxRect::new(2000, 100, 2900, 700));
        let seen = |front: Option<Layer>, layers: &[Layer]| Snapshot { nearest: nearest(&[ONE, TWO], front, || layers.to_vec(), &[]), ..Snapshot::default() };
        let snapshot = seen(Some(notes), &[notes, mail, film]);
        assert_eq!((snapshot.nearest_on(ONE), snapshot.nearest_on(TWO)), (Some(8), Some(9)));
        assert!(snapshot.covered().is_empty());
        let snapshot = seen(Some(notes), &[notes, film]);
        assert_eq!((snapshot.nearest_on(TWO), snapshot.covered()), (Some(7), vec![TWO]));
        // Nothing on the first display, and a display that is not one of them.
        let snapshot = seen(Some(film), &[film]);
        assert_eq!((snapshot.nearest_on(ONE), snapshot.nearest_on(PxRect::new(0, 0, 10, 10))), (None, None));
    }

    #[test]
    fn an_app_keeps_its_display_to_itself_while_the_person_works_on_another() {
        let film = layer(7, TWO);
        let notes = layer(8, PxRect::new(100, 100, 900, 700));
        assert_eq!(covered(&[ONE, TWO], Some(notes), &[notes, film], &[]), [(7, TWO)]);
        // The person goes to the film: the same, and the other display is not covered by it.
        assert_eq!(covered(&[ONE, TWO], Some(film), &[film, notes], &[]), [(7, TWO)]);
        // Nothing but the desktop on the first display: the film is as full as before.
        assert_eq!(covered(&[ONE, TWO], None, &[film], &[]), [(7, TWO)]);
        // And both of them at once.
        assert_eq!(covered(&[ONE, TWO], Some(layer(9, ONE)), &[layer(9, ONE), film], &[]), [(9, ONE), (7, TWO)]);
    }

    #[test]
    fn a_window_opened_over_a_full_screen_app_brings_the_bar_back_on_that_display_only() {
        let film = layer(7, TWO);
        let game = layer(9, ONE);
        let notes = layer(8, PxRect::new(2000, 100, 2900, 700));
        assert_eq!(covered(&[ONE, TWO], Some(notes), &[notes, game, film], &[]), [(9, ONE)]);
        // It stays there when the person goes on to the game.
        assert_eq!(covered(&[ONE, TWO], Some(game), &[game, notes, film], &[]), [(9, ONE)]);
        // A maximised window on the first display reaches a few pixels onto the second. That is not on top of the film.
        let large = layer(10, PxRect::new(-8, -8, 1928, 1168));
        assert_eq!(covered(&[ONE, TWO], Some(large), &[large, film], &[]), [(7, TWO)]);
    }

    #[test]
    fn what_is_kept_above_all_others_is_passed_over_unless_it_fills_the_display_or_is_in_front() {
        let film = layer(7, TWO);
        let notes = layer(8, PxRect::new(100, 100, 900, 700));
        let clock = Layer { kept_above: true, ..layer(5, PxRect::new(4000, 100, 4300, 200)) };
        assert_eq!(covered(&[ONE, TWO], Some(notes), &[clock, notes, film], &[]), [(7, TWO)]);
        // In front it is the window the person works in.
        assert!(covered(&[ONE, TWO], Some(clock), &[clock, notes, film], &[]).is_empty());
        // A player that keeps itself above all others and fills the display.
        let player = Layer { kept_above: true, ..layer(6, TWO) };
        assert_eq!(covered(&[ONE, TWO], Some(notes), &[clock, player, notes], &[]), [(6, TWO)]);
    }

    #[test]
    fn a_window_that_cannot_be_a_full_screen_one_covers_nothing() {
        // Settings of ours, or one whose program says so. An ordinary one is on top all the same.
        let film = layer(7, TWO);
        let notes = layer(8, PxRect::new(100, 100, 900, 700));
        let settings = Layer { may_fill: false, ..layer(3, PxRect::new(2100, 100, 2900, 700)) };
        assert!(covered(&[ONE, TWO], None, &[settings, notes, film], &[]).is_empty());
        let sheet = Layer { may_fill: false, kept_above: true, ..layer(4, TWO) };
        assert_eq!(covered(&[ONE, TWO], Some(notes), &[sheet, notes, film], &[]), [(7, TWO)], "one laid over everything is passed over");
        assert!(covered(&[ONE, TWO], Some(notes), &[sheet, notes], &[]).is_empty());
    }

    #[test]
    fn with_several_displays_a_window_is_remembered_with_the_display_it_filled() {
        let notes = layer(8, PxRect::new(100, 100, 900, 700));
        let shy = layer(7, PxRect::new(1920, 0, 4480, 1439));
        assert!(covered(&[ONE, TWO], Some(notes), &[notes, shy], &[]).is_empty());
        let had = |window, display| [filling(window, display)];
        assert_eq!(covered(&[ONE, TWO], Some(notes), &[notes, shy], &had(7, TWO)), [(7, TWO)]);
        assert!(covered(&[ONE, TWO], Some(notes), &[notes, shy], &had(7, ONE)).is_empty());
        assert!(covered(&[ONE, TWO], Some(notes), &[notes, shy], &had(8, TWO)).is_empty());
    }

    #[test]
    fn while_windows_is_changing_the_displays_nothing_is_covered() {
        assert!(covered(&[], Some(layer(7, ONE)), &[layer(7, ONE)], &[]).is_empty());
        // A window that is on none of them, as a minimised one is.
        let away = layer(7, PxRect::new(-32000, -32000, -31840, -31972));
        assert!(covered(&[ONE, TWO], Some(away), &[away], &[]).is_empty());
        assert!(nearest(&[ONE, TWO], Some(away), || vec![away], &[]).is_empty());
    }

    /// The real windows of this computer, read as the tracker reads them with several displays. Nothing is
    /// changed and nothing about them is printed.
    #[test]
    fn the_windows_on_the_screen_can_be_read_from_front_to_back() {
        let (state, _) = state_with(Vec::new(), 0);
        // None of them is listed here, so none is a layer, whatever is open.
        assert!(state.layers(&[ONE, TWO]).is_empty());
        assert_eq!(place_of(hwnd(424_242)), PxRect::default());
        assert!(!is_cloaked(hwnd(424_242)));
    }

    // The report timer ----------------------------------------------------------------------------

    #[test]
    fn a_lone_change_is_reported_after_the_short_delay() {
        assert_eq!(notify_delay(None), NOTIFY_DELAY_MS);
        assert_eq!(notify_delay(Some(Duration::from_millis(500))), NOTIFY_DELAY_MS);
        assert_eq!(notify_delay(Some(Duration::from_secs(3600))), NOTIFY_DELAY_MS);
    }

    #[test]
    fn changes_that_keep_coming_are_reported_a_hundred_milliseconds_apart() {
        assert_eq!(notify_delay(Some(Duration::from_millis(0))), 100);
        assert_eq!(notify_delay(Some(Duration::from_millis(10))), 90);
        assert_eq!(notify_delay(Some(Duration::from_millis(60))), NOTIFY_DELAY_MS);
        assert_eq!(notify_delay(Some(Duration::from_millis(70))), NOTIFY_DELAY_MS);
    }

    #[test]
    fn the_timer_is_started_once_and_left_alone_until_it_fires() {
        let start = Instant::now();
        let mut throttle = Throttle::default();
        assert_eq!(throttle.start_wanted(start), Some(NOTIFY_DELAY_MS));
        throttle.started();
        // A stream of changes while it runs does not restart it.
        for ms in [1, 5, 20, 39] {
            assert_eq!(throttle.start_wanted(start + Duration::from_millis(ms)), None);
        }
        throttle.fired(start + Duration::from_millis(40));
        // The next change, soon after, waits out the rest of the hundred milliseconds.
        assert_eq!(throttle.start_wanted(start + Duration::from_millis(50)), Some(90));
        assert_eq!(throttle.start_wanted(start + Duration::from_millis(500)), Some(NOTIFY_DELAY_MS));
    }

    #[test]
    fn a_timer_that_windows_refused_is_tried_again_by_the_next_change() {
        let now = Instant::now();
        let throttle = Throttle::default();
        // `SetTimer` failed, so `started` is not called.
        assert!(throttle.start_wanted(now).is_some());
        assert!(throttle.start_wanted(now).is_some());
    }

    #[test]
    fn a_lost_timer_is_forgotten_by_the_rescan() {
        let now = Instant::now();
        let mut throttle = Throttle::default();
        throttle.started();
        assert_eq!(throttle.start_wanted(now), None);
        throttle.forget();
        assert!(throttle.start_wanted(now).is_some());
        // Forgetting does not count as a report: the time of the last real one still holds.
        throttle.fired(now);
        throttle.started();
        throttle.forget();
        assert_eq!(throttle.start_wanted(now + Duration::from_millis(10)), Some(90));
    }
}
