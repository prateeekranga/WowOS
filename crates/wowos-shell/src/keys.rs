//! Keys that work wherever the keyboard happens to be: the shortcuts for Search and for the view of all
//! windows, the Windows key pressed by itself, and Alt+Tab.
//!
//! The shortcuts are ordinary system-wide hot keys. The Windows key and Alt+Tab cannot be claimed that way,
//! so a low-level keyboard hook has two tasks. It watches for the Windows key being pressed and released with
//! nothing in between; every other use of the key (Win+E, Win+arrow, Win+L and the rest) passes through
//! untouched. And, when the App Switcher is on, it keeps Tab and the few keys that steer the switcher from the
//! program in front for as long as the switcher is open (`switcher::Machine` decides). Alt itself always goes
//! through. The hook runs inside this program only; nothing is loaded into other programs,
//! and it is gone the moment this program ends.

use std::cell::RefCell;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, HOT_KEY_MODIFIERS, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT, MOD_WIN, RegisterHotKey, SendInput, UnregisterHotKey,
    VIRTUAL_KEY, VK_CONTROL, VK_LMENU, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN, VK_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, PostThreadMessageW, SetWindowsHookExW,
    UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_APP, WM_KEYUP, WM_QUIT, WM_SYSKEYUP,
};

use crate::control::{Chord, INJECTED_TAG};
use crate::switcher::{self, Step};

/// A key code Windows assigns to nothing. Typing it while the Windows key is down makes the
/// press count as a combination, so the Start menu stays shut. `control::activate` types it
/// between Alt going down and up for the same reason: a bare Alt tap lights the menu bar of the
/// app that had the keyboard.
pub(crate) const MASK_KEY: VIRTUAL_KEY = VIRTUAL_KEY(0xE8);

const WM_TAP: u32 = WM_APP + 1;
const WM_REINSTALL: u32 = WM_APP + 2;
const WM_STEP: u32 = WM_APP + 3;

/// The modifiers and key of a chord, as the hot-key call wants them. A chord with no modifier
/// is refused: it would take an ordinary key away from every program.
pub fn hotkey_parts(chord: &Chord) -> Option<(HOT_KEY_MODIFIERS, u32)> {
    let mut modifiers = HOT_KEY_MODIFIERS(0);
    for modifier in &chord.modifiers {
        modifiers |= match *modifier {
            VK_CONTROL => MOD_CONTROL,
            VK_SHIFT => MOD_SHIFT,
            VK_MENU => MOD_ALT,
            VK_LWIN => MOD_WIN,
            _ => return None,
        };
    }
    (modifiers.0 != 0).then_some((modifiers, u32::from(chord.key.0)))
}

/// Whether a chord may be taken from every program as one of the shortcuts in the settings. It must be
/// one that is usable at all (`hotkey_parts`) and one that no program or Windows uses every day:
/// Ctrl and Shift alone are the programs' own (Ctrl+C, Ctrl+Shift+T), so Alt or the Windows key must
/// be in it; Alt alone with the keys that close, switch and escape (Alt+F4, Alt+Tab, Alt+Esc) or with an
/// arrow (Alt+Left goes back in a browser), and the Windows key alone with a letter, a digit, an arrow or
/// Tab (Win+E, Win+1, Win+Up, Win+Tab), are not given away either. Everything the Settings page offers
/// passes; this is for a value that came some other way, such as a settings file edited by hand.
pub fn may_be_taken(chord: &Chord) -> bool {
    let Some((modifiers, key)) = hotkey_parts(chord) else { return false };
    let (alt, win) = (modifiers.0 & MOD_ALT.0 != 0, modifiers.0 & MOD_WIN.0 != 0);
    if !alt && !win {
        return false;
    }
    let only_alt = modifiers.0 == MOD_ALT.0;
    let only_win = modifiers.0 == MOD_WIN.0;
    let letter_or_digit = matches!(key, 0x30..=0x39 | 0x41..=0x5A);
    let arrow = matches!(key, 0x25..=0x28);
    !(only_alt && (matches!(key, 0x73 | 0x09 | 0x1B) || arrow) || only_win && (letter_or_digit || arrow || key == 0x09))
}

/// A system-wide shortcut. While it is held, pressing the chord sends `WM_HOTKEY` with `id` to
/// the window.
pub struct Hotkey {
    window: HWND,
    id: i32,
}

impl Hotkey {
    /// Fails when the text is not a usable chord or another program already holds it.
    pub fn register(window: HWND, id: i32, chord: &str) -> Option<Hotkey> {
        let (modifiers, key) = hotkey_parts(&Chord::parse(chord)?)?;
        // SAFETY: the window is ours and lives on the calling thread.
        unsafe { RegisterHotKey(Some(window), id, modifiers | MOD_NOREPEAT, key) }.ok()?;
        Some(Hotkey { window, id })
    }

    pub fn release(self) {
        // SAFETY: undoing our own registration.
        let _ = unsafe { UnregisterHotKey(Some(self.window), self.id) };
    }
}

/// One key going down or up, as the hook sees it.
#[derive(Clone, Copy, Debug)]
struct KeyEvent {
    key: VIRTUAL_KEY,
    up: bool,
    /// Typed by us.
    ours: bool,
    /// Typed by some program rather than a person.
    injected: bool,
    /// Ctrl, Alt or Shift is being held.
    modified: bool,
    /// Taps are wanted right now.
    enabled: bool,
    /// For a Windows key going down: the system already had it down, so this is the key
    /// repeating while held and not a new press.
    repeat: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    /// Let the key through as if we were not here.
    Pass,
    /// The Windows key was pressed and released alone: keep the release from the system.
    Tap,
}

/// Decides whether a release of the Windows key ends a press of it alone.
#[derive(Default)]
struct Machine {
    left: bool,
    right: bool,
    /// Something else happened while the key was down, so this press is a combination.
    combined: bool,
}

impl Machine {
    fn held(&self) -> bool {
        self.left || self.right
    }

    fn key(&mut self, event: KeyEvent) -> Verdict {
        if event.ours {
            return Verdict::Pass;
        }
        let windows_key = event.key == VK_LWIN || event.key == VK_RWIN;
        // Another program typing is never a tap, and must not be allowed to complete one.
        if event.injected || !windows_key {
            if self.held() && (event.injected || !event.up) {
                self.combined = true;
            }
            return Verdict::Pass;
        }
        let left = event.key == VK_LWIN;
        let (this, other) = if left { (self.left, self.right) } else { (self.right, self.left) };
        if !event.up {
            // The key repeats while held; only the first press counts. But a press we believe
            // is still going on, of a key the system says was up, is a new one: its release
            // went where no hook sees it, which is what Win+L and a prompt for an
            // administrator do.
            if !this || !event.repeat {
                self.combined = other || event.modified;
            }
            if left {
                self.left = true;
            } else {
                self.right = true;
            }
            return Verdict::Pass;
        }
        if left {
            self.left = false;
        } else {
            self.right = false;
        }
        if this && !other && !self.combined && event.enabled { Verdict::Tap } else { Verdict::Pass }
    }
}

thread_local! {
    static MACHINE: RefCell<Machine> = RefCell::new(Machine::default());
    static SWITCHER: RefCell<switcher::Machine> = RefCell::new(switcher::Machine::default());
}

static INSTALLED: AtomicBool = AtomicBool::new(false);
/// The Windows key's lone press is ours to take right now: no app has the whole display.
static ENABLED: AtomicBool = AtomicBool::new(true);
/// What the person asked for. The hook is there for either; a task that is not asked for passes every key.
static TAPS_WANTED: AtomicBool = AtomicBool::new(false);
static SWITCHING_WANTED: AtomicBool = AtomicBool::new(false);
/// The switcher is over and it was not a key that ended it (`KeyHook::switcher_over`). The next key finds this out.
static SWITCHER_OVER: AtomicBool = AtomicBool::new(false);
static WORKER_THREAD: AtomicU32 = AtomicU32::new(0);

fn held(key: VIRTUAL_KEY) -> bool {
    // SAFETY: plain query.
    unsafe { GetAsyncKeyState(i32::from(key.0)) < 0 }
}

/// Whether Windows says that an Alt key is down now. For whoever has to find out that a release was never seen.
pub fn alt_down() -> bool {
    held(VK_MENU)
}

/// Called by Windows for every key, on the hook's own thread, before any program sees the key.
/// It must answer quickly: Windows silently drops a hook that dawdles.
unsafe extern "system" fn on_key(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code == 0 {
        // SAFETY: for this code Windows passes a pointer to a KBDLLHOOKSTRUCT valid for the call.
        let info = unsafe { &*(lparam.0 as *const KBDLLHOOKSTRUCT) };
        let message = wparam.0 as u32;
        let key = VIRTUAL_KEY(info.vkCode as u16);
        let event = KeyEvent {
            key,
            up: message == WM_KEYUP || message == WM_SYSKEYUP,
            ours: info.dwExtraInfo == INJECTED_TAG,
            injected: info.flags.contains(LLKHF_INJECTED),
            modified: (key == VK_LWIN || key == VK_RWIN) && (held(VK_CONTROL) || held(VK_MENU) || held(VK_SHIFT)),
            enabled: ENABLED.load(Ordering::Relaxed) && TAPS_WANTED.load(Ordering::Relaxed),
            // The hook runs before the system notes the change, so this is the state before
            // the event.
            repeat: (key == VK_LWIN || key == VK_RWIN) && held(key),
        };
        let verdict = MACHINE.with(|machine| machine.try_borrow_mut().map_or(Verdict::Pass, |mut m| m.key(event)));
        if switch(key, event.up, event.ours, event.injected, info.time) {
            return LRESULT(1);
        }
        if verdict == Verdict::Tap {
            // The worker finishes the job; typing from inside the hook can deadlock with other hooks.
            // SAFETY: posting to a thread id; if the worker has gone the key simply passes.
            let told = unsafe { PostThreadMessageW(WORKER_THREAD.load(Ordering::Relaxed), WM_TAP, WPARAM(usize::from(key.0)), LPARAM(0)) };
            if told.is_ok() {
                return LRESULT(1);
            }
        }
    }
    // SAFETY: forwarding the unmodified arguments of this call.
    unsafe { CallNextHookEx(None, code, wparam, lparam) }
}

/// What the App Switcher does with one key: whether it is kept from the programs. A step it takes is handed to the worker, never done here.
/// Nothing but the key is looked at while the switcher is off and shut, and when the worker cannot be told the key goes on as if the switcher
/// were not there, and everything that was kept is forgotten, so that no key is left kept.
fn switch(key: VIRTUAL_KEY, up: bool, ours: bool, injected: bool, time: u32) -> bool {
    let wanted = SWITCHING_WANTED.load(Ordering::Relaxed);
    SWITCHER.with(|cell| {
        let Ok(mut machine) = cell.try_borrow_mut() else { return false };
        // Before the key is looked at, so that a Tab that opens it anew is not shut by the word about the last time.
        if SWITCHER_OVER.swap(false, Ordering::Relaxed) {
            machine.shut();
        }
        if machine.can_skip(key, wanted) {
            return false;
        }
        let press = switcher::Press {
            key,
            up,
            ours,
            injected,
            repeat: !up && held(key),
            time,
            left_alt: held(VK_LMENU),
            right_alt: held(VK_RMENU),
            ctrl: held(VK_CONTROL),
            shift: held(VK_SHIFT),
            win: held(VK_LWIN) || held(VK_RWIN),
            enabled: wanted,
        };
        let verdict = machine.key(press);
        if let Some(step) = verdict.step {
            // SAFETY: posting to a thread id; if the worker has gone the key simply passes.
            let word = switcher::pack(step, press.shift);
            let told = unsafe { PostThreadMessageW(WORKER_THREAD.load(Ordering::Relaxed), WM_STEP, WPARAM(word), LPARAM(0)) };
            if told.is_err() {
                *machine = switcher::Machine::default();
                return false;
            }
        }
        verdict.keep
    })
}

fn typed(key: VIRTUAL_KEY, up: bool, extended: bool) -> INPUT {
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    if extended {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: key, wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: INJECTED_TAG } },
    }
}

/// Releases the Windows key on the person's behalf, after first making the press look like a
/// combination. The system saw the key go down but we kept its release.
fn finish_tap(key: VIRTUAL_KEY) {
    let inputs = [typed(MASK_KEY, false, false), typed(MASK_KEY, true, false), typed(key, true, true)];
    // SAFETY: the slice is valid and the size given is that of one element.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

/// Types a key that means nothing, once. While Alt is held it keeps Alt let go alone from lighting the menu bar of the app in front, and
/// Alt and Shift let go from changing the input language. Before an app is gone to it makes Windows count us as the last to give input,
/// which lets `control::activate` through at the first attempt (the same trick as `finish_tap`). `switcher::needs_mask` says when. The keys
/// that are kept never reach Windows, so Windows sees no key between them.
fn mask_alt() {
    let inputs = [typed(MASK_KEY, false, false), typed(MASK_KEY, true, false)];
    // SAFETY: the slice is valid and the size given is that of one element.
    unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
}

fn install() -> Option<HHOOK> {
    MACHINE.with(|machine| *machine.borrow_mut() = Machine::default());
    SWITCHER.with(|machine| *machine.borrow_mut() = switcher::Machine::default());
    // SAFETY: the callback is a plain function that lives for the whole program.
    unsafe {
        let module = GetModuleHandleW(None).ok()?;
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), Some(module.into()), 0).ok()
    }
}

fn thread_messages(mut each: impl FnMut(&MSG)) {
    let mut message = MSG::default();
    // SAFETY: `message` is a valid MSG for the call that fills it.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        each(&message);
    }
}

fn post(thread: u32, message: u32) {
    if thread != 0 {
        // SAFETY: posting to a thread id; fails harmlessly if the thread is gone.
        let _ = unsafe { PostThreadMessageW(thread, message, WPARAM(0), LPARAM(0)) };
    }
}

/// The keyboard hook, with its two tasks: the Windows key and the App Switcher. One at a time.
pub struct KeyHook {
    hook_thread: u32,
    worker_thread: u32,
}

impl KeyHook {
    /// Starts watching. `on_tap` runs on a thread of its own each time the Windows key is pressed and
    /// released alone, and `on_step` on the same thread for each step of the App Switcher; neither may wait for long.
    /// Neither task does anything until it is asked for (`want`). Returns `None` if Windows refuses the hook or one is already installed.
    pub fn install(on_tap: impl Fn() + Send + 'static, on_step: impl Fn(Step) + Send + 'static) -> Option<KeyHook> {
        if INSTALLED.swap(true, Ordering::SeqCst) {
            return None;
        }
        // Whatever switched taps off for the last hook has no say over this one.
        ENABLED.store(true, Ordering::Relaxed);
        (TAPS_WANTED.store(false, Ordering::Relaxed), SWITCHING_WANTED.store(false, Ordering::Relaxed));
        let (worker_started, worker_id) = mpsc::channel();
        let worker = thread::Builder::new().name("wowos-keys-worker".into()).spawn(move || {
            // SAFETY: plain call.
            let _ = worker_started.send(unsafe { GetCurrentThreadId() });
            thread_messages(|message| {
                if message.message == WM_TAP {
                    finish_tap(VIRTUAL_KEY(message.wParam.0 as u16));
                    on_tap();
                } else if message.message == WM_STEP
                    && let Some((step, shift)) = switcher::unpack(message.wParam.0)
                {
                    if switcher::needs_mask(step, shift) {
                        mask_alt();
                    }
                    on_step(step);
                }
            });
            // The hook is gone, and nothing will say when Alt is let go: whatever is open is given up.
            on_step(Step::Cancel);
        });
        let worker_thread = worker.ok().and_then(|_| worker_id.recv_timeout(Duration::from_secs(2)).ok());
        let Some(worker_thread) = worker_thread else {
            INSTALLED.store(false, Ordering::SeqCst);
            return None;
        };
        WORKER_THREAD.store(worker_thread, Ordering::Relaxed);

        let (hook_started, hook_id) = mpsc::channel();
        let hooked = thread::Builder::new().name("wowos-keys".into()).spawn(move || {
            let mut hook = install();
            // SAFETY: plain call.
            let _ = hook_started.send(hook.map(|_| unsafe { GetCurrentThreadId() }));
            if hook.is_none() {
                return;
            }
            thread_messages(|message| {
                if message.message == WM_REINSTALL {
                    if let Some(old) = hook.take() {
                        // SAFETY: removing our own hook.
                        let _ = unsafe { UnhookWindowsHookEx(old) };
                    }
                    hook = install();
                    if hook.is_none() {
                        log::warn!("the keyboard hook could not be put back");
                    }
                }
            });
            if let Some(hook) = hook {
                // SAFETY: removing our own hook.
                let _ = unsafe { UnhookWindowsHookEx(hook) };
            }
        });
        let hook_thread = hooked.ok().and_then(|_| hook_id.recv_timeout(Duration::from_secs(2)).ok()).flatten();
        let Some(hook_thread) = hook_thread else {
            post(worker_thread, WM_QUIT);
            WORKER_THREAD.store(0, Ordering::Relaxed);
            INSTALLED.store(false, Ordering::SeqCst);
            return None;
        };
        Some(KeyHook { hook_thread, worker_thread })
    }

    /// Which tasks are wanted now: taps of the Windows key, and the App Switcher. The one that is not wanted passes every key. Switching
    /// the switcher off while it is open gives it up at the next key (`switcher::Machine`), and the worker is told.
    pub fn want(taps: bool, switching: bool) {
        TAPS_WANTED.store(taps, Ordering::Relaxed);
        SWITCHING_WANTED.store(switching, Ordering::Relaxed);
    }

    /// The switcher is over and it was not a key that ended it: an icon was clicked, or there was nowhere to go. Without this word its keys
    /// would go on being kept until Alt is let go, and do nothing.
    pub fn switcher_over() {
        SWITCHER_OVER.store(true, Ordering::Relaxed);
    }

    /// Switches taps of the Windows key off for a while without removing the hook, for example while a program has the whole
    /// display. The key then behaves exactly as it does without us.
    pub fn set_enabled(enabled: bool) {
        ENABLED.store(enabled, Ordering::Relaxed);
    }

    /// Installs the hook afresh. Windows can drop a hook without saying so, for instance around
    /// sleep; this is cheap enough to do whenever that may have happened.
    pub fn reinstall(&self) {
        post(self.hook_thread, WM_REINSTALL);
    }

    /// Stops watching. The Windows key is the system's again.
    pub fn remove(self) {
        post(self.hook_thread, WM_QUIT);
        post(self.worker_thread, WM_QUIT);
        WORKER_THREAD.store(0, Ordering::Relaxed);
        INSTALLED.store(false, Ordering::SeqCst);
    }
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::VK_TAB;

    use super::*;

    const A: VIRTUAL_KEY = VIRTUAL_KEY(0x41);

    fn event(key: VIRTUAL_KEY, up: bool) -> KeyEvent {
        KeyEvent { key, up, ours: false, injected: false, modified: false, enabled: true, repeat: false }
    }

    /// The key going down again because it is being held.
    fn repeat(key: VIRTUAL_KEY) -> KeyEvent {
        KeyEvent { repeat: true, ..event(key, false) }
    }

    fn run(events: &[KeyEvent]) -> Vec<Verdict> {
        let mut machine = Machine::default();
        events.iter().map(|e| machine.key(*e)).collect()
    }

    #[test]
    fn the_key_alone_is_a_tap() {
        assert_eq!(run(&[event(VK_LWIN, false), event(VK_LWIN, true)]), [Verdict::Pass, Verdict::Tap]);
        assert_eq!(run(&[event(VK_RWIN, false), event(VK_RWIN, true)]), [Verdict::Pass, Verdict::Tap]);
    }

    #[test]
    fn holding_the_key_still_ends_in_one_tap() {
        let verdicts = run(&[event(VK_LWIN, false), repeat(VK_LWIN), repeat(VK_LWIN), event(VK_LWIN, true)]);
        assert_eq!(verdicts.last(), Some(&Verdict::Tap));
        assert_eq!(verdicts.iter().filter(|v| **v == Verdict::Tap).count(), 1);
    }

    #[test]
    fn holding_the_key_does_not_undo_a_combination() {
        let verdicts = run(&[event(VK_LWIN, false), event(A, false), event(A, true), repeat(VK_LWIN), event(VK_LWIN, true)]);
        assert!(verdicts.iter().all(|v| *v == Verdict::Pass));
    }

    #[test]
    fn a_release_that_was_never_seen_does_not_spoil_the_next_tap() {
        // Win+L: the screen locks, and the key is let go where the hook cannot see.
        let mut machine = Machine::default();
        machine.key(event(VK_LWIN, false));
        machine.key(event(A, false));
        // Back at the desktop, the key is pressed and released alone.
        assert_eq!(machine.key(event(VK_LWIN, false)), Verdict::Pass);
        assert_eq!(machine.key(event(VK_LWIN, true)), Verdict::Tap);
    }

    #[test]
    fn combinations_pass_untouched() {
        let verdicts = run(&[event(VK_LWIN, false), event(A, false), event(A, true), event(VK_LWIN, true)]);
        assert!(verdicts.iter().all(|v| *v == Verdict::Pass));
        // And the next lone press is a tap again.
        let mut machine = Machine::default();
        for e in [event(VK_LWIN, false), event(A, false), event(A, true), event(VK_LWIN, true), event(VK_LWIN, false)] {
            machine.key(e);
        }
        assert_eq!(machine.key(event(VK_LWIN, true)), Verdict::Tap);
    }

    #[test]
    fn a_modifier_held_first_makes_it_a_combination() {
        let down = KeyEvent { modified: true, ..event(VK_LWIN, false) };
        assert_eq!(run(&[down, event(VK_LWIN, true)]), [Verdict::Pass, Verdict::Pass]);
    }

    #[test]
    fn a_key_released_during_the_press_does_not_spoil_it() {
        // Someone lets go of a letter they were already holding.
        assert_eq!(run(&[event(VK_LWIN, false), event(A, true), event(VK_LWIN, true)]).last(), Some(&Verdict::Tap));
    }

    #[test]
    fn both_windows_keys_together_are_not_a_tap() {
        let verdicts = run(&[event(VK_LWIN, false), event(VK_RWIN, false), event(VK_LWIN, true), event(VK_RWIN, true)]);
        assert!(verdicts.iter().all(|v| *v == Verdict::Pass));
    }

    #[test]
    fn our_own_typing_is_invisible() {
        let ours = KeyEvent { ours: true, ..event(MASK_KEY, false) };
        assert_eq!(run(&[event(VK_LWIN, false), ours, event(VK_LWIN, true)]).last(), Some(&Verdict::Tap));
        // The release we type after a tap must not look like a second one.
        let release = KeyEvent { ours: true, ..event(VK_LWIN, true) };
        assert_eq!(run(&[event(VK_LWIN, false), event(VK_LWIN, true), release]), [Verdict::Pass, Verdict::Tap, Verdict::Pass]);
    }

    #[test]
    fn other_programs_typing_never_makes_a_tap() {
        let fake_down = KeyEvent { injected: true, ..event(VK_LWIN, false) };
        let fake_up = KeyEvent { injected: true, ..event(VK_LWIN, true) };
        assert_eq!(run(&[fake_down, fake_up]), [Verdict::Pass, Verdict::Pass]);
        // A program typing while the key is really held turns the press into a combination.
        let typed = KeyEvent { injected: true, ..event(A, true) };
        assert_eq!(run(&[event(VK_LWIN, false), typed, event(VK_LWIN, true)]).last(), Some(&Verdict::Pass));
    }

    #[test]
    fn nothing_is_a_tap_while_switched_off() {
        let up = KeyEvent { enabled: false, ..event(VK_LWIN, true) };
        assert_eq!(run(&[event(VK_LWIN, false), up]), [Verdict::Pass, Verdict::Pass]);
    }

    #[test]
    fn a_release_without_a_press_is_ignored() {
        assert_eq!(run(&[event(VK_LWIN, true)]), [Verdict::Pass]);
    }

    #[test]
    fn shortcuts_need_a_modifier() {
        let parts = |text: &str| Chord::parse(text).and_then(|chord| hotkey_parts(&chord));
        assert_eq!(parts("Alt+Space"), Some((MOD_ALT, 0x20)));
        assert_eq!(parts("Ctrl+Shift+K"), Some((MOD_CONTROL | MOD_SHIFT, 0x4B)));
        assert_eq!(parts("Win+F1"), Some((MOD_WIN, 0x70)));
        assert_eq!(parts("F5"), None);
        assert_eq!(parts("K"), None);
    }

    #[test]
    fn a_shortcut_may_not_be_one_that_programs_or_windows_use_every_day() {
        let may = |text: &str| Chord::parse(text).is_some_and(|chord| may_be_taken(&chord));
        // What the Settings page offers: for Search, for all windows and for those of one app. The empty text,
        // which means "no shortcut", is offered too; it is kept before a chord is ever asked about.
        for text in ["Alt+Space", "Ctrl+Alt+Space", "Win+Alt+Space", "Win+Ctrl+Up", "Alt+F3", "Win+Ctrl+Down", "Ctrl+Alt+F3"] {
            assert!(may(text), "{text}");
        }
        // Not offered by the page, but let through for a value written by hand: the rule only keeps out
        // what a program or Windows uses every day, it does not list what is allowed.
        for text in ["Ctrl+Shift+Alt+K", "Win+F1", "Win+Space", "Alt+F1", "Win+Shift+Space"] {
            assert!(may(text), "{text}");
        }
        // The programs' own.
        for text in ["Ctrl+C", "Ctrl+V", "Ctrl+X", "Ctrl+Z", "Ctrl+A", "Ctrl+S", "Ctrl+W", "Ctrl+Q", "Ctrl+Shift+T", "Ctrl+Space", "Shift+F10", "Ctrl+F4", "Ctrl+Up", "Alt+Left", "Alt+Up"] {
            assert!(!may(text), "{text}");
        }
        // Windows' own.
        for text in ["Alt+F4", "Alt+Tab", "Alt+Esc", "Win+E", "Win+D", "Win+R", "Win+L", "Win+1", "Win+Up", "Win+Left", "Win+Tab"] {
            assert!(!may(text), "{text}");
        }
        // Not a shortcut at all.
        for text in ["F5", "K", "", "Ctrl+", "Banana"] {
            assert!(!may(text), "{text:?}");
        }
    }

    #[test]
    fn a_switcher_that_is_over_without_a_key_is_shut_before_the_next_key_is_looked_at() {
        let alt_tab = switcher::Press {
            key: VK_TAB,
            up: false,
            ours: false,
            injected: false,
            repeat: false,
            time: 0,
            left_alt: true,
            right_alt: false,
            ctrl: false,
            shift: false,
            win: false,
            enabled: true,
        };
        SWITCHER.with(|machine| assert!(machine.borrow_mut().key(alt_tab).keep && machine.borrow().is_open()));
        KeyHook::switcher_over();
        assert!(!switch(A, false, false, false, 0), "the key is the program's");
        // Here nobody takes the steps, and a step that cannot be handed over makes the machine forget everything. That it still knows of the Tab
        // that is down shows that there was no step: it was shut before it saw the key.
        SWITCHER.with(|machine| assert!(!machine.borrow().is_open() && !machine.borrow().can_skip(A, false)));
        assert!(!SWITCHER_OVER.load(Ordering::Relaxed), "the word counts once");
    }
}
