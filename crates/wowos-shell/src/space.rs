//! Space in File Explorer's lists of files, for a look at what is selected.
//!
//! Space is an ordinary system-wide hot key here, but one that is held only while a list of files has the keyboard
//! ([`explorer::list_in_front`]). It is given back the moment another window comes to the front or someone begins to change a name.
//! There is no keyboard hook: of what is typed there, this program sees Space and nothing else. Escape is held as well for as long as
//! something is shown.
//!
//! A key that everybody types must not go missing, so:
//! - The thread that holds it waits for nothing. Whatever has to be asked of Explorer is asked on another one.
//! - It is given back as soon as Windows says which window comes to the front next, which is before that one is there.
//! - When the key comes, it is looked again who it is for. If that is not the list, it is typed again for whoever has the keyboard now.
//! - Letters typed in a list find a file by its name, and names have spaces in them. Space goes to Explorer then ([`Typing`]).

use std::cell::Cell;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey, VIRTUAL_KEY, VK_BACK, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LBUTTON, VK_LEFT, VK_MBUTTON,
    VK_NEXT, VK_PRIOR, VK_RBUTTON, VK_RETURN, VK_RIGHT, VK_SPACE, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, EVENT_OBJECT_FOCUS, EVENT_OBJECT_SELECTIONWITHIN, EVENT_SYSTEM_FOREGROUND, GetForegroundWindow, GetMessageW, GetWindowThreadProcessId, KillTimer,
    MSG, PM_NOREMOVE, PeekMessageW, PostThreadMessageW, SetTimer, WINEVENT_OUTOFCONTEXT, WM_APP, WM_HOTKEY, WM_QUIT, WM_TIMER,
};

use crate::control::Chord;
use crate::explorer;
use crate::runloop::current_thread;
use crate::util::{hwnd, hwnd_id};

/// What there is to hear from the list of files that has the keyboard.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    /// Space, in the list of this window.
    Space(isize),
    Escape,
    /// Something else may be selected in the list of this window. Only said while something is shown.
    Moved(isize),
    /// The list does not have the keyboard any more. Only said while something is shown.
    Left,
}

/// The way of other threads to the one that has the keys. Nothing here waits.
#[derive(Debug, Default)]
pub struct Keys {
    /// 0 while there is no such thread.
    thread: AtomicU32,
    open: AtomicBool,
}

impl Keys {
    /// Something is shown, or no longer.
    pub fn set_open(&self, open: bool) {
        if self.open.swap(open, Ordering::SeqCst) != open {
            self.post(WM_LOOK, 0);
        }
    }

    /// Space was pressed where there was nothing to show, so the list is to have it.
    pub fn pass_on(&self) {
        self.post(WM_PASS_ON, 0);
    }

    /// Gives the keys back and ends [`run`].
    pub fn stop(&self) {
        self.post(WM_QUIT, 0);
    }

    /// For tests in which nobody types: does what Windows does when Space is pressed, or Escape.
    #[cfg(debug_assertions)]
    pub fn pretend(&self, escape: bool) {
        self.post(WM_HOTKEY, if escape { ESCAPE } else { SPACE } as usize);
    }

    fn post(&self, message: u32, what: usize) {
        let thread = self.thread.load(Ordering::SeqCst);
        if thread != 0 {
            // SAFETY: a plain call; it fails harmlessly when the thread is gone.
            let _ = unsafe { PostThreadMessageW(thread, message, WPARAM(what), LPARAM(0)) };
        }
    }
}

const WM_LOOK: u32 = WM_APP + 1;
const WM_PASS_ON: u32 = WM_APP + 2;
const SPACE: i32 = 1;
const ESCAPE: i32 = 2;
/// How long the key is left alone after it was typed for someone else, so that it is not caught again on its way, milliseconds.
const ON_ITS_WAY: u32 = 30;

/// How long after a letter has found a file Space still belongs to the name that is being typed.
const TYPING: Duration = Duration::from_millis(1000);
/// What people move in a list with. Anything that comes to be selected while one of them is down was chosen with it.
const HANDS: [VIRTUAL_KEY; 14] = [
    VK_LBUTTON, VK_RBUTTON, VK_MBUTTON, VK_LEFT, VK_UP, VK_RIGHT, VK_DOWN, VK_HOME, VK_END, VK_PRIOR, VK_NEXT, VK_TAB, VK_RETURN, VK_BACK,
];

/// Whether a name is being typed in the list. This program does not see the letters. But when something else comes to be selected and
/// none of [`HANDS`] had to do with it, a letter did it.
#[derive(Debug, Default)]
struct Typing {
    last: Option<Instant>,
}

impl Typing {
    /// Something else is selected.
    fn moved(&mut self, by_hand: bool, now: Instant) {
        self.last = (!by_hand).then_some(now);
    }

    /// Whether Space, pressed now, is part of a name. If it is, the name goes on.
    fn takes_space(&mut self, now: Instant) -> bool {
        let goes_on = self.last.is_some_and(|last| now.saturating_duration_since(last) < TYPING);
        self.last = goes_on.then_some(now);
        goes_on
    }
}

/// Whether one of [`HANDS`] is down, or was pressed since this was last asked. Each is asked, because asking also forgets.
fn by_hand() -> bool {
    HANDS.iter().fold(false, |any, key| {
        // SAFETY: a plain query. The lowest bit is not reliable where other programs ask as well; then the button being down has to do.
        any | (unsafe { GetAsyncKeyState(i32::from(key.0)) } as u16 & 0x8001 != 0)
    })
}

/// What Windows has said since the last look. It is said to a function of its own, on this thread.
#[derive(Clone, Copy, Default)]
struct Said {
    moved: bool,
    by_hand: bool,
    /// The window that comes to the front, if another one does.
    front: Option<isize>,
    /// The thread has been told to look.
    told: bool,
}

thread_local! {
    static SAID: Cell<Said> = const { Cell::new(Said { moved: false, by_hand: false, front: None, told: false }) };
}

unsafe extern "system" fn on_event(_: HWINEVENTHOOK, event: u32, window: HWND, _: i32, _: i32, _: u32, _: u32) {
    let mut said = SAID.get();
    if event == EVENT_SYSTEM_FOREGROUND {
        said.front = Some(hwnd_id(window));
    } else {
        said.moved = true;
        said.by_hand |= by_hand();
    }
    if !said.told {
        // SAFETY: a plain call to this very thread.
        said.told = unsafe { PostThreadMessageW(current_thread(), WM_LOOK, WPARAM(0), LPARAM(0)) }.is_ok();
    }
    SAID.set(said);
}

/// Something Windows was asked to say, until it is dropped.
struct Listening(HWINEVENTHOOK);

impl Listening {
    /// For the events from `first` to `last`, of one process or of all (0).
    fn to(first: u32, last: u32, process: u32) -> Listening {
        // SAFETY: the function lives as long as the program, and is called on this thread, which handles its messages.
        Listening(unsafe { SetWinEventHook(first, last, None, Some(on_event), process, 0, WINEVENT_OUTOFCONTEXT) })
    }
}

impl Drop for Listening {
    fn drop(&mut self) {
        // SAFETY: undoes what was set up above, on the same thread.
        let _ = unsafe { UnhookWinEvent(self.0) };
    }
}

/// A hot key, held while there is one of these.
struct Held(i32);

impl Held {
    /// None when another program has it.
    fn new(id: i32, key: VIRTUAL_KEY) -> Option<Held> {
        // SAFETY: a plain call. The key comes to this thread.
        unsafe { RegisterHotKey(None, id, MOD_NOREPEAT, u32::from(key.0)) }.ok().map(|()| Held(id))
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        // SAFETY: undoes what was done above, on the same thread.
        let _ = unsafe { UnregisterHotKey(None, self.0) };
    }
}

#[derive(Default)]
struct Holder {
    space: Option<Held>,
    escape: Option<Held>,
    /// The window that Windows has named last as the one that comes to the front. One that is only just being opened may take a good while
    /// to get there. Until then the one before it is still said to be in front, and that it has got there is not said at all.
    front: isize,
    /// The window whose list has the keyboard.
    list: Option<isize>,
    typing: Typing,
    /// The process whose lists are listened to, while a window of Explorer is in front.
    explorer: Option<(u32, Listening)>,
    /// The timer that runs while Space is on its way to someone else.
    waiting: Option<usize>,
}

impl Holder {
    /// Sees where the keyboard is and holds the keys accordingly.
    fn look(&mut self, open: bool, hear: &impl Fn(Heard)) {
        let said = SAID.take();
        self.front = said.front.unwrap_or(self.front);
        self.listen();
        let list = self.list_in_front();
        if list != self.list {
            let had = std::mem::replace(&mut self.list, list).is_some();
            // What was pressed before is not what will move in this list.
            by_hand();
            self.typing = Typing::default();
            if had && open {
                hear(Heard::Left);
            }
        } else if said.moved && let Some(list) = list {
            self.typing.moved(said.by_hand, Instant::now());
            if open {
                hear(Heard::Moved(list));
            }
        }
        self.hold(list.is_some(), open);
    }

    fn hold(&mut self, in_list: bool, open: bool) {
        for (held, wanted, id, key) in [(&mut self.space, in_list && self.waiting.is_none(), SPACE, VK_SPACE), (&mut self.escape, in_list && open, ESCAPE, VK_ESCAPE)] {
            if !wanted {
                *held = None;
            } else if held.is_none() {
                *held = Held::new(id, key);
            }
        }
    }

    /// The window whose list has the keyboard, unless another one is about to have it.
    fn list_in_front(&self) -> Option<isize> {
        explorer::is_explorer(hwnd(self.front)).then(explorer::list_in_front).flatten().map(hwnd_id)
    }

    /// Listens to where the keyboard is within Explorer, but only while it is in front, or about to be: every program says such things all the
    /// time. So a window that has been a while on its way is noticed when the keyboard comes into it.
    fn listen(&mut self) {
        let mut process = 0;
        if explorer::is_explorer(hwnd(self.front)) {
            // SAFETY: a plain query.
            unsafe { GetWindowThreadProcessId(hwnd(self.front), Some(&mut process)) };
        }
        if self.explorer.as_ref().map_or(0, |(listened, _)| *listened) != process {
            self.explorer = (process != 0).then(|| (process, Listening::to(EVENT_OBJECT_FOCUS, EVENT_OBJECT_SELECTIONWITHIN, process)));
        }
    }

    fn pressed(&mut self, open: bool, hear: &impl Fn(Heard)) {
        match self.list_in_front() {
            Some(list) if open || !self.typing.takes_space(Instant::now()) => hear(Heard::Space(list)),
            // Someone has begun to type a name, or to do something else, in the very moment.
            _ => self.pass_on(),
        }
    }

    /// Types Space for whoever has the keyboard.
    fn pass_on(&mut self) {
        // Otherwise it would come back here.
        self.space = None;
        Chord { modifiers: Vec::new(), key: VK_SPACE }.send();
        if let Some(timer) = self.waiting.take() {
            stop(timer);
        }
        // SAFETY: a plain call. The timer's message comes to this thread.
        let timer = unsafe { SetTimer(None, 0, ON_ITS_WAY, None) };
        self.waiting = (timer != 0).then_some(timer);
    }
}

fn stop(timer: usize) {
    // SAFETY: a plain call.
    let _ = unsafe { KillTimer(None, timer) };
}

/// Holds the keys, as long as they are wanted, and tells `hear` what comes of it, which must not wait. Returns when [`Keys::stop`] is
/// called. One at a time.
pub fn run(keys: &Keys, hear: impl Fn(Heard)) {
    let mut message = MSG::default();
    // SAFETY: `message` is valid. This gives the thread a queue, without which nothing could be posted to it.
    let _ = unsafe { PeekMessageW(&mut message, None, WM_APP, WM_APP, PM_NOREMOVE) };
    keys.thread.store(current_thread(), Ordering::SeqCst);
    let _front = Listening::to(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, 0);
    // SAFETY: a plain query.
    let mut holder = Holder { front: hwnd_id(unsafe { GetForegroundWindow() }), ..Holder::default() };
    let open = || keys.open.load(Ordering::SeqCst);
    holder.look(open(), &hear);
    // SAFETY: `message` is valid for the calls that fill and read it.
    while unsafe { GetMessageW(&mut message, None, 0, 0) }.0 > 0 {
        match (message.message, message.wParam.0) {
            (WM_LOOK, _) => holder.look(open(), &hear),
            (WM_PASS_ON, _) => holder.pass_on(),
            (WM_HOTKEY, id) if id == SPACE as usize => holder.pressed(open(), &hear),
            (WM_HOTKEY, id) if id == ESCAPE as usize => hear(Heard::Escape),
            (WM_TIMER, timer) if holder.waiting == Some(timer) => {
                holder.waiting = None;
                stop(timer);
                holder.look(open(), &hear);
            }
            // SAFETY: as above.
            _ => _ = unsafe { DispatchMessageW(&message) },
        }
    }
    keys.thread.store(0, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::sync::mpsc;
    use std::thread;

    use super::*;

    #[test]
    fn space_belongs_to_a_name_that_is_being_typed() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut typing = Typing::default();
        assert!(!typing.takes_space(at(0)), "nothing was typed");
        // "my file": the letters come before the space, and the next space soon after.
        typing.moved(false, at(100));
        assert!(typing.takes_space(at(500)) && typing.takes_space(at(1400)));
        assert!(!typing.takes_space(at(2500)), "the name was finished long ago");
        assert!(!typing.takes_space(at(2600)));
        // Chosen with an arrow key or the mouse, also in the middle of it.
        typing.moved(false, at(3000));
        typing.moved(true, at(3100));
        assert!(!typing.takes_space(at(3110)));
    }

    #[test]
    #[ignore = "holds Space for a moment if File Explorer is in front"]
    fn live_the_keys_are_given_back_at_the_end() {
        let keys = Arc::new(Keys::default());
        let (tell, hear) = mpsc::channel();
        let holding = keys.clone();
        let thread = thread::spawn(move || run(&holding, move |heard| {
            let _ = tell.send(heard);
        }));
        thread::sleep(Duration::from_millis(300));
        assert_ne!(keys.thread.load(Ordering::SeqCst), 0);
        keys.set_open(true);
        keys.set_open(false);
        thread::sleep(Duration::from_millis(100));
        keys.stop();
        thread.join().expect("it ends");
        assert_eq!((keys.thread.load(Ordering::SeqCst), hear.try_iter().count()), (0, 0));
        for (id, key) in [(SPACE, VK_SPACE), (ESCAPE, VK_ESCAPE)] {
            assert!(Held::new(id, key).is_some(), "{key:?} is free again");
        }
        // Nobody is there to be told any more, and nothing happens.
        keys.set_open(true);
        keys.pass_on();
    }
}
