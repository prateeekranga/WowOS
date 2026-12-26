//! The App Switcher, without Windows in it: what the keys mean, where the choice stands, and in which order the apps are offered.
//!
//! Alt and Tab open it. Everything here is decided from plain values, so that each order of presses and releases that a person can
//! produce is a test. `keys.rs` feeds `Machine` from the keyboard hook and acts on the answer; `Cursor` and `order` are for the
//! core, which keeps the choice while the sheet is up.
//!
//! The rule that matters most: Alt itself is never kept from the program in front. Only the keys that belong to the switcher are
//! (Tab and the keys that move or end the choice), and a key whose press was kept has its release kept too, and no other does.

use windows::Win32::UI::Input::KeyboardAndMouse::{
    VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_END, VK_ESCAPE, VK_HOME, VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL,
    VK_RETURN, VK_RIGHT, VK_RMENU, VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP,
};

use crate::dock_model::is_reserved;
use crate::tracker::AppSnapshot;

/// What the keys ask of the switcher, in the order in which they come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// The first Tab with Alt held: the switcher is open. `back` with Shift held.
    Begin { back: bool },
    /// Tab or an arrow. `repeat`: the key is only being held down.
    Move { back: bool, repeat: bool },
    First,
    Last,
    /// Enter: go to the chosen app now.
    Go,
    /// Alt was let go: go to the chosen app.
    Commit,
    /// Escape, or anything else that ends it without going: everything stays as it was.
    Cancel,
}

impl Step {
    /// The step as a number, for the message from the hook to the thread that works.
    pub fn code(self) -> usize {
        match self {
            Step::Begin { back } => 1 | usize::from(back) << 4,
            Step::Move { back, repeat } => 2 | usize::from(back) << 4 | usize::from(repeat) << 5,
            Step::First => 3,
            Step::Last => 4,
            Step::Go => 5,
            Step::Commit => 6,
            Step::Cancel => 7,
        }
    }

    pub fn from_code(code: usize) -> Option<Step> {
        let (back, repeat) = (code & 1 << 4 != 0, code & 1 << 5 != 0);
        Some(match code & 0xF {
            1 if code >> 5 == 0 => Step::Begin { back },
            2 if code >> 6 == 0 => Step::Move { back, repeat },
            3 if code >> 4 == 0 => Step::First,
            4 if code >> 4 == 0 => Step::Last,
            5 if code >> 4 == 0 => Step::Go,
            6 if code >> 4 == 0 => Step::Commit,
            7 if code >> 4 == 0 => Step::Cancel,
            _ => return None,
        })
    }
}

/// The bit of a step's number that says that Shift was held when the key was pressed.
const SHIFT_BIT: usize = 1 << 8;

/// A step and whether Shift was held, as the one number that goes from the hook to the thread that works.
pub fn pack(step: Step, shift: bool) -> usize {
    step.code() | if shift { SHIFT_BIT } else { 0 }
}

pub fn unpack(word: usize) -> Option<(Step, bool)> {
    Step::from_code(word & !SHIFT_BIT).map(|step| (step, word & SHIFT_BIT != 0))
}

/// Whether the thread that works types a key that means nothing before it acts on this step.
/// - The first Tab, always: else Alt let go alone would light the menu of the app in front.
/// - A step that goes to an app (Alt let go, Enter): the last input was the person's, so Windows would refuse `control::activate` the first
///   `SetForegroundWindow`, flash the app's button, and let only a later attempt through. Input from us makes us the program that last had
///   some, as the Windows key does before Search opens (`finish_tap`).
/// - Each new press of a key that moves the choice, or goes, with Shift held: Windows changes the input language when Alt and Shift are
///   let go with no key between, and the keys that are kept never reach it.
pub fn needs_mask(step: Step, shift: bool) -> bool {
    match step {
        Step::Begin { .. } | Step::Commit | Step::Go => true,
        Step::Move { repeat: false, .. } | Step::First | Step::Last => shift,
        Step::Move { repeat: true, .. } | Step::Cancel => false,
    }
}

/// One key going down or up, with what the system said about the keyboard just before it.
#[derive(Clone, Copy, Debug)]
pub struct Press {
    pub key: VIRTUAL_KEY,
    pub up: bool,
    /// Typed by us.
    pub ours: bool,
    /// Typed by some program rather than a person.
    pub injected: bool,
    /// For a press: the system had the key down already, so this is it repeating. It never says so of a key that was kept: the system
    /// notes a key only after the hook has let it by (`Machine::key` knows those repeats by their time).
    pub repeat: bool,
    /// When the system says that it happened, in milliseconds that wrap round (`KBDLLHOOKSTRUCT.time`).
    pub time: u32,
    /// Whether the left and the right Alt were down.
    pub left_alt: bool,
    pub right_alt: bool,
    pub ctrl: bool,
    pub shift: bool,
    pub win: bool,
    /// The switcher is wanted now: it is switched on, WowOS is ready, and no game has the display.
    pub enabled: bool,
}

/// What the hook does with a key.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Verdict {
    /// The key is kept from the programs. Never true for Alt.
    pub keep: bool,
    pub step: Option<Step>,
}

const PASS: Verdict = Verdict { keep: false, step: None };

/// How soon after another event of the same key a press of it is that key being held down: the longest wait before a held key repeats that
/// Windows lets a person choose is a second. A press that comes later than this, with no release between, means that the release was lost.
const REPEAT_WITHIN: u32 = 1200;

fn is_alt(key: VIRTUAL_KEY) -> bool {
    matches!(key, VK_LMENU | VK_RMENU | VK_MENU)
}

/// The keys that do not end the choice when they go down while it is made.
fn is_modifier(key: VIRTUAL_KEY) -> bool {
    matches!(key, VK_SHIFT | VK_LSHIFT | VK_RSHIFT | VK_CONTROL | VK_LCONTROL | VK_RCONTROL | VK_LWIN | VK_RWIN)
}

/// The keys that belong to the switcher while it is open, and what each asks for. Shift decides which way Tab goes.
fn own_step(key: VIRTUAL_KEY, shift: bool, repeat: bool) -> Option<Step> {
    Some(match key {
        VK_TAB => Step::Move { back: shift, repeat },
        VK_LEFT | VK_UP => Step::Move { back: true, repeat },
        VK_RIGHT | VK_DOWN => Step::Move { back: false, repeat },
        VK_HOME => Step::First,
        VK_END => Step::Last,
        VK_RETURN => Step::Go,
        VK_ESCAPE => Step::Cancel,
        _ => return None,
    })
}

/// Decides, key by key, whether the keyboard is the switcher's. It remembers only whether the switcher is open and which presses it kept.
#[derive(Debug, Default)]
pub struct Machine {
    open: bool,
    /// The keys whose press was kept, each with the time of its last event. A handful at most: the keys that belong to the switcher.
    kept: Vec<(VIRTUAL_KEY, u32)>,
}

impl Machine {
    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Whether this key can be passed without asking the keyboard anything: nothing is open or kept, and the key could not open it.
    /// Lets the hook do nothing at all for most keys.
    pub fn can_skip(&self, key: VIRTUAL_KEY, wanted: bool) -> bool {
        !self.open && self.kept.is_empty() && !(wanted && key == VK_TAB)
    }

    /// What the keys had opened is over, and it was not a key that ended it: an icon was clicked, or there was nowhere to go. The keys are the
    /// programs' again, though Alt is still held, and the next Tab opens it anew. A key that was kept and is still down is kept until it is up.
    pub fn shut(&mut self) {
        self.open = false;
    }

    fn keep(&mut self, key: VIRTUAL_KEY, time: u32) {
        match self.kept.iter_mut().find(|(kept, _)| *kept == key) {
            Some((_, last)) => *last = time,
            None => self.kept.push((key, time)),
        }
    }

    fn is_kept(&self, key: VIRTUAL_KEY) -> bool {
        self.kept.iter().any(|(kept, _)| *kept == key)
    }

    fn forget(&mut self, key: VIRTUAL_KEY) {
        self.kept.retain(|(kept, _)| *kept != key);
    }

    /// The step for a press of one of the switcher's own keys while it is open.
    fn own(&mut self, press: Press) -> Verdict {
        let Some(step) = own_step(press.key, press.shift, press.repeat) else { return PASS };
        // A key that was already down when it opened is the program's, and so are its repeats: keeping them would leave the
        // program with a key that is down and never comes up.
        if press.repeat && !self.is_kept(press.key) {
            return PASS;
        }
        self.keep(press.key, press.time);
        // These end it, and are not given a second go by being held.
        self.open = !matches!(step, Step::Go | Step::Cancel);
        Verdict { keep: true, step: Some(step) }
    }

    pub fn key(&mut self, press: Press) -> Verdict {
        // What a program types is not the person's, with one exception. Someone whose Windows key is made into an Alt key by a remapping
        // program opens the switcher with an Alt that is typed and a Tab that is their own, and the Alt let go is typed as well.
        if press.ours || press.injected && !(press.up && is_alt(press.key)) {
            return PASS;
        }
        let last = self.kept.iter().find(|(kept, _)| *kept == press.key).map(|(_, time)| *time);
        let kept = last.is_some();
        // The system never notes a key that was kept, so it never calls the next press of one a repeat: a press that follows an event of the
        // same key by no more than the wait of a held key is.
        let repeat = press.repeat || last.is_some_and(|last| press.time.wrapping_sub(last) <= REPEAT_WITHIN);
        let press = Press { repeat, ..press };
        if press.up {
            if kept {
                self.forget(press.key);
                return Verdict { keep: true, step: None };
            }
        } else if kept && !repeat {
            // A press of a key we kept comes again, and not soon: its release went where no hook sees (the screen was locked).
            self.forget(press.key);
        } else if kept {
            self.keep(press.key, press.time);
        }
        let held = press.left_alt || press.right_alt;
        // What goes on after this key, for a key of ours that is held down after it ended.
        let held_on = Verdict { keep: kept && !press.up && press.repeat, step: None };

        if self.open && !press.enabled {
            self.open = false;
            return Verdict { step: Some(Step::Cancel), ..held_on };
        }
        if is_alt(press.key) {
            // Alt is the program's own, always. A first Alt that goes down while it is open means that the last one came up where no hook saw
            // it (the program in front ran as administrator for a moment): what was open is given up, so that this Alt+Tab begins afresh.
            if !press.up && self.open && !held {
                self.open = false;
                return Verdict { keep: false, step: Some(Step::Cancel) };
            }
            // Letting go of the last Alt is what chooses.
            let other = match press.key {
                VK_LMENU => press.right_alt,
                VK_RMENU => press.left_alt,
                _ => false,
            };
            if press.up && self.open && !other {
                self.open = false;
                return Verdict { keep: false, step: Some(Step::Commit) };
            }
            return PASS;
        }
        if self.open && !held && !press.up {
            // Alt was let go where no hook saw it. The switcher is shut, and this key is an ordinary one.
            self.open = false;
            return Verdict { step: Some(Step::Cancel), ..held_on };
        }
        if press.up {
            return PASS;
        }
        if self.open {
            if own_step(press.key, press.shift, press.repeat).is_some() {
                return self.own(press);
            }
            if is_modifier(press.key) {
                return PASS;
            }
            // Any other key is for the program in front (Alt+F4), and the switcher gets out of its way.
            self.open = false;
            return Verdict { keep: false, step: Some(Step::Cancel) };
        }
        let begins = press.key == VK_TAB && press.enabled && held && !press.ctrl && !press.win && !press.repeat;
        if begins {
            self.open = true;
            self.keep(VK_TAB, press.time);
            return Verdict { keep: true, step: Some(Step::Begin { back: press.shift }) };
        }
        held_on
    }
}

/// The choice among `len` apps. It starts on the first, which is the app in front when `front_first` says so.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Cursor {
    len: usize,
    at: usize,
    /// The app in front is not the first of the list (the desktop is, or a window of WowOS's own, or an app with all its windows put away):
    /// the first Tab then chooses the first app, and Shift+Tab the last, since there is no app in front to step on from.
    outside: bool,
}

impl Cursor {
    pub fn new(len: usize, front_first: bool) -> Cursor {
        Cursor { len, at: 0, outside: !front_first }
    }

    pub fn at(&self) -> usize {
        self.at
    }

    /// Moves for a step that moves. Returns whether the choice changed. A key that is held stops at either end, and a new press goes round.
    pub fn apply(&mut self, step: Step) -> bool {
        let before = self.at;
        let last = self.len.saturating_sub(1);
        match step {
            Step::Begin { back } if self.outside => self.at = if back { last } else { 0 },
            Step::Begin { back } => self.go(back, false),
            Step::Move { back, repeat } => self.go(back, repeat),
            Step::First => self.at = 0,
            Step::Last => self.at = last,
            Step::Go | Step::Commit | Step::Cancel => {}
        }
        self.at != before
    }

    /// Puts the choice on one app, for a pointer that is on its icon. A place beyond the last is the last.
    pub fn put(&mut self, at: usize) {
        self.at = at.min(self.len.saturating_sub(1));
    }

    fn go(&mut self, back: bool, held: bool) {
        let last = self.len.saturating_sub(1);
        self.at = match (back, self.at) {
            (false, at) if at >= last => if held { last } else { 0 },
            (false, at) => at + 1,
            (true, 0) => if held { 0 } else { last },
            (true, at) => at - 1,
        };
    }
}

/// The apps to offer, as indexes into `apps`: the one used last first, as `used` says (app identifiers, last used first; an app it does not
/// know of comes after those it does, in the order of `apps`), and an app whose windows are all minimised after every app that has one
/// open. The apps that the dock leaves out of its icons are left out, and an app is one icon, however many windows it has.
pub fn order(apps: &[AppSnapshot], used: &[String]) -> Vec<usize> {
    let mut listed: Vec<usize> = (0..apps.len()).filter(|at| !is_reserved(&apps[*at].meta.id) && !apps[*at].windows.is_empty()).collect();
    let rank = |at: &usize| used.iter().position(|id| *id == apps[*at].meta.id).unwrap_or(usize::MAX);
    let away = |at: &usize| apps[*at].windows.iter().all(|window| window.minimized);
    // Stable, so that apps the list does not know stay in the order they appeared.
    listed.sort_by_key(|at| (away(at), rank(at)));
    listed
}

/// Puts `id` first in a list of app identifiers, last used first. One line to the tracker, which hears of every change of the app in front.
pub fn touch(used: &mut Vec<String>, id: &str) {
    if used.first().is_some_and(|first| first == id) {
        return;
    }
    used.retain(|known| known != id);
    used.insert(0, id.to_owned());
}

#[cfg(test)]
mod tests {
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_A, VK_F4};

    use super::*;
    use crate::tracker::{AppMeta, WindowSnapshot};

    fn press(key: VIRTUAL_KEY) -> Press {
        Press {
            key,
            up: false,
            ours: false,
            injected: false,
            repeat: false,
            time: 0,
            left_alt: false,
            right_alt: false,
            ctrl: false,
            shift: false,
            win: false,
            enabled: true,
        }
    }

    /// A press while Alt is held, which is how the system reports it.
    fn with_alt(key: VIRTUAL_KEY) -> Press {
        Press { left_alt: true, ..press(key) }
    }

    fn release(key: VIRTUAL_KEY) -> Press {
        Press { up: true, ..press(key) }
    }

    /// A key that went by being held down: the system notes it and says that it repeats.
    fn held(key: VIRTUAL_KEY) -> Press {
        Press { repeat: true, ..with_alt(key) }
    }

    /// A key that was kept being held down. The system never noted it, so it says nothing of a repeat; only the time tells.
    fn again(key: VIRTUAL_KEY) -> Press {
        Press { time: 400, ..with_alt(key) }
    }

    /// A press that comes long after the last event of the key.
    fn later(press: Press) -> Press {
        Press { time: 5_000, ..press }
    }

    /// Alt is let go: the system still counts it as down when the hook is called.
    fn alt_up() -> Press {
        Press { up: true, left_alt: true, ..press(VK_LMENU) }
    }

    fn run(presses: &[Press]) -> Vec<Verdict> {
        let mut machine = Machine::default();
        presses.iter().map(|p| machine.key(*p)).collect()
    }

    fn steps(verdicts: &[Verdict]) -> Vec<Step> {
        verdicts.iter().filter_map(|v| v.step).collect()
    }

    const FORWARD: Step = Step::Move { back: false, repeat: false };
    const BEGIN: Step = Step::Begin { back: false };
    const KEPT: Verdict = Verdict { keep: true, step: None };

    #[test]
    fn alt_and_tab_open_it_and_letting_go_of_alt_chooses() {
        let verdicts = run(&[press(VK_LMENU), with_alt(VK_TAB), Press { left_alt: true, ..release(VK_TAB) }, alt_up()]);
        assert_eq!(verdicts[0], PASS, "Alt is the program's");
        assert_eq!(verdicts[1], Verdict { keep: true, step: Some(BEGIN) });
        assert_eq!(verdicts[2], KEPT, "the release of a kept press is kept");
        assert_eq!(verdicts[3], Verdict { keep: false, step: Some(Step::Commit) }, "and Alt itself goes on");
    }

    #[test]
    fn shift_turns_the_first_tab_round() {
        let verdicts = run(&[Press { shift: true, ..with_alt(VK_TAB) }]);
        assert_eq!(verdicts[0].step, Some(Step::Begin { back: true }));
    }

    #[test]
    fn tab_before_alt_is_the_programs_own() {
        // Tab is held, and then Alt: the repeats of Tab are not an Alt+Tab.
        let verdicts = run(&[press(VK_TAB), Press { repeat: true, ..with_alt(VK_TAB) }, held(VK_TAB), release(VK_TAB), alt_up()]);
        assert!(verdicts.iter().all(|v| *v == PASS), "{verdicts:?}");
    }

    #[test]
    fn only_a_tab_can_open_it_so_that_no_other_key_is_looked_at_while_it_is_shut() {
        let machine = Machine::default();
        assert!(machine.can_skip(VK_A, true) && machine.can_skip(VK_ESCAPE, true) && machine.can_skip(VK_LMENU, true));
        assert!(!machine.can_skip(VK_TAB, true));
        assert!(machine.can_skip(VK_TAB, false), "switched off");
        let mut open = Machine::default();
        open.key(with_alt(VK_TAB));
        assert!(!open.can_skip(VK_A, false), "a key that is kept, or an open one, is looked at even when it is switched off");
        // Alt is let go and the choice is over, but Tab is still down: its repeats and its release are still kept.
        open.key(alt_up());
        assert!(!open.is_open() && !open.can_skip(VK_TAB, false) && !open.can_skip(VK_A, false));
        open.key(release(VK_TAB));
        assert!(open.can_skip(VK_A, false) && open.can_skip(VK_TAB, false), "and nothing is looked at once all is up");
    }

    #[test]
    fn tab_without_alt_is_never_ours() {
        assert_eq!(run(&[press(VK_TAB), release(VK_TAB)]), [PASS, PASS]);
    }

    #[test]
    fn tab_goes_on_and_shift_tab_goes_back() {
        let back = Press { shift: true, ..with_alt(VK_TAB) };
        let verdicts = run(&[with_alt(VK_TAB), release(VK_TAB), with_alt(VK_TAB), release(VK_TAB), back]);
        assert_eq!(steps(&verdicts), [BEGIN, FORWARD, Step::Move { back: true, repeat: false }]);
    }

    #[test]
    fn a_held_tab_is_reported_as_held_and_never_reaches_the_program() {
        let verdicts = run(&[with_alt(VK_TAB), again(VK_TAB), again(VK_TAB)]);
        assert_eq!(steps(&verdicts)[1..], [Step::Move { back: false, repeat: true }; 2]);
        assert!(verdicts.iter().all(|v| v.keep));
    }

    #[test]
    fn alt_let_go_first_keeps_the_rest_of_the_tab_from_the_program() {
        let verdicts = run(&[with_alt(VK_TAB), alt_up(), Press { left_alt: false, ..again(VK_TAB) }, release(VK_TAB)]);
        assert_eq!(steps(&verdicts), [BEGIN, Step::Commit]);
        assert_eq!((verdicts[2], verdicts[3]), (KEPT, KEPT), "a Tab that was kept goes on being kept until it is up");
        // And the next press of Tab, without Alt, is the program's again.
        let mut machine = Machine::default();
        for p in [with_alt(VK_TAB), alt_up(), release(VK_TAB)] {
            machine.key(p);
        }
        assert_eq!(machine.key(press(VK_TAB)), PASS);
    }

    #[test]
    fn the_arrows_home_and_end_move_while_it_is_open_and_not_otherwise() {
        let arrows = [VK_RIGHT, VK_DOWN, VK_LEFT, VK_UP, VK_HOME, VK_END].map(with_alt);
        let verdicts = run(&[&[with_alt(VK_TAB)][..], &arrows].concat());
        assert_eq!(
            steps(&verdicts),
            [
                BEGIN,
                FORWARD,
                FORWARD,
                Step::Move { back: true, repeat: false },
                Step::Move { back: true, repeat: false },
                Step::First,
                Step::Last
            ]
        );
        assert!(verdicts.iter().all(|v| v.keep));
        // With Alt held but nothing open, an arrow is the program's (Alt+Left goes back in a browser).
        assert_eq!(run(&[with_alt(VK_LEFT), with_alt(VK_HOME)]), [PASS, PASS]);
    }

    #[test]
    fn escape_gives_up_and_enter_goes_at_once() {
        let verdicts = run(&[with_alt(VK_TAB), with_alt(VK_ESCAPE), alt_up()]);
        assert_eq!(steps(&verdicts), [BEGIN, Step::Cancel], "Alt let go afterwards chooses nothing");
        let verdicts = run(&[with_alt(VK_TAB), with_alt(VK_RETURN), alt_up()]);
        assert_eq!(steps(&verdicts), [BEGIN, Step::Go]);
        assert!(verdicts[1].keep);
    }

    #[test]
    fn after_escape_the_next_tab_with_alt_still_held_opens_it_again() {
        let verdicts = run(&[with_alt(VK_TAB), with_alt(VK_ESCAPE), release(VK_ESCAPE), release(VK_TAB), with_alt(VK_TAB)]);
        assert_eq!(steps(&verdicts), [BEGIN, Step::Cancel, BEGIN]);
        assert_eq!((verdicts[2], verdicts[3]), (KEPT, KEPT));
    }

    #[test]
    fn after_a_click_the_keys_are_the_programs_and_a_tab_with_alt_still_held_opens_it_again() {
        let mut machine = Machine::default();
        machine.key(with_alt(VK_TAB));
        machine.shut();
        // The Tab that opened it may still be down. It is kept until it is up, and asks for nothing more.
        assert_eq!((machine.key(again(VK_TAB)), machine.key(release(VK_TAB))), (KEPT, KEPT));
        assert_eq!(machine.key(with_alt(VK_LEFT)), PASS, "Alt+Left goes back in a browser");
        assert_eq!(machine.key(with_alt(VK_TAB)), Verdict { keep: true, step: Some(BEGIN) });
        machine.shut();
        assert_eq!(machine.key(alt_up()), PASS, "letting go of Alt after a click goes nowhere else");
    }

    #[test]
    fn another_key_in_between_ends_it_and_goes_to_the_program() {
        let verdicts = run(&[with_alt(VK_TAB), with_alt(VK_F4), alt_up()]);
        assert_eq!(verdicts[1], Verdict { keep: false, step: Some(Step::Cancel) }, "Alt+F4 is for the program in front");
        assert_eq!(steps(&verdicts), [BEGIN, Step::Cancel]);
    }

    #[test]
    fn a_modifier_in_between_changes_nothing() {
        let shift = Press { shift: true, ..with_alt(VK_LSHIFT) };
        let ctrl = Press { ctrl: true, ..with_alt(VK_LCONTROL) };
        let verdicts = run(&[with_alt(VK_TAB), release(VK_TAB), shift, ctrl, with_alt(VK_TAB)]);
        assert_eq!((verdicts[2], verdicts[3]), (PASS, PASS));
        assert_eq!(steps(&verdicts), [BEGIN, FORWARD]);
    }

    #[test]
    fn two_alts_choose_when_the_last_is_let_go() {
        let left_up = Press { up: true, left_alt: true, right_alt: true, ..press(VK_LMENU) };
        let right_up = Press { up: true, right_alt: true, ..press(VK_RMENU) };
        let verdicts = run(&[Press { right_alt: true, ..with_alt(VK_TAB) }, left_up, right_up]);
        assert_eq!(steps(&verdicts), [BEGIN, Step::Commit]);
        assert_eq!(verdicts[1], PASS, "one Alt is still down");
    }

    #[test]
    fn control_or_windows_with_alt_and_tab_is_not_ours() {
        let ctrl = Press { ctrl: true, ..with_alt(VK_TAB) };
        let win = Press { win: true, ..with_alt(VK_TAB) };
        assert_eq!(run(&[ctrl, win]), [PASS, PASS]);
    }

    #[test]
    fn a_program_typing_is_not_a_person() {
        let typed = Press { injected: true, ..with_alt(VK_TAB) };
        assert_eq!(run(&[typed]), [PASS]);
        // Not while it is open either: no key that a program presses moves or ends the choice, or is kept.
        let typed = |key: VIRTUAL_KEY| Press { injected: true, ..with_alt(key) };
        let verdicts = run(&[with_alt(VK_TAB), typed(VK_ESCAPE), typed(VK_RIGHT), typed(VK_F4), typed(VK_LMENU)]);
        assert_eq!(steps(&verdicts), [BEGIN]);
        assert!(verdicts[1..].iter().all(|verdict| !verdict.keep));
    }

    #[test]
    fn an_alt_that_a_remapping_program_holds_down_chooses_when_it_is_let_go() {
        // The Windows key made into Alt: the Alt is typed by the program, and the Tab is the person's own.
        let typed = |press: Press| Press { injected: true, ..press };
        let verdicts = run(&[typed(press(VK_LMENU)), with_alt(VK_TAB), release(VK_TAB), typed(alt_up())]);
        assert_eq!(steps(&verdicts), [BEGIN, Step::Commit]);
        assert!(!verdicts[0].keep && !verdicts[3].keep, "Alt itself goes on, whoever types it");
        // The person's own Alt is still down: nothing is chosen yet.
        let other = typed(Press { up: true, left_alt: true, right_alt: true, ..press(VK_RMENU) });
        assert_eq!(steps(&run(&[with_alt(VK_TAB), other])), [BEGIN]);
        // And with nothing open it is nobody's.
        assert_eq!(run(&[typed(alt_up())]), [PASS]);
    }

    #[test]
    fn our_own_typing_is_invisible() {
        // `control::activate` types Alt and a key that means nothing, and its release of Alt must not end anything.
        let mask = Press { ours: true, ..with_alt(crate::keys::MASK_KEY) };
        let alt = Press { ours: true, ..alt_up() };
        let verdicts = run(&[with_alt(VK_TAB), mask, alt]);
        assert_eq!(steps(&verdicts), [BEGIN]);
    }

    #[test]
    fn nothing_starts_while_it_is_switched_off() {
        let off = Press { enabled: false, ..with_alt(VK_TAB) };
        assert_eq!(run(&[off, Press { enabled: false, ..release(VK_TAB) }]), [PASS, PASS]);
    }

    #[test]
    fn switched_off_while_open_it_is_given_up_and_the_kept_key_is_still_released_with_it() {
        let off = |p: Press| Press { enabled: false, ..p };
        let verdicts = run(&[with_alt(VK_TAB), off(again(VK_TAB)), off(release(VK_TAB)), off(alt_up())]);
        assert_eq!(steps(&verdicts), [BEGIN, Step::Cancel]);
        assert_eq!(verdicts[1], Verdict { keep: true, step: Some(Step::Cancel) }, "the repeat of a kept key is still kept");
        assert_eq!(verdicts[2], KEPT);
        assert_eq!(verdicts[3], PASS);
    }

    #[test]
    fn a_release_of_alt_that_was_never_seen_shuts_it_at_the_next_key() {
        // The screen was locked while it was open. Back at the desktop Alt is up, and the first key says so.
        let mut machine = Machine::default();
        machine.key(with_alt(VK_TAB));
        assert_eq!(machine.key(press(VK_RIGHT)), Verdict { keep: false, step: Some(Step::Cancel) }, "the arrow is the program's");
        assert!(!machine.is_open());
        // The Tab that was kept has its release lost too; the next press of it is new and not a repeat, and starts afresh.
        assert_eq!(machine.key(later(with_alt(VK_TAB))), Verdict { keep: true, step: Some(BEGIN) });
    }

    #[test]
    fn a_release_that_was_never_seen_does_not_keep_the_next_release() {
        let mut machine = Machine::default();
        machine.key(with_alt(VK_TAB));
        machine.key(press(VK_RIGHT));
        // Tab came down again without Alt: it is not ours, and what is kept for it is forgotten.
        assert_eq!(machine.key(later(press(VK_TAB))), PASS);
        assert_eq!(machine.key(release(VK_TAB)), PASS);
    }

    #[test]
    fn an_alt_that_goes_down_afresh_shuts_what_a_release_nobody_saw_left_open() {
        let mut machine = Machine::default();
        machine.key(with_alt(VK_TAB));
        assert_eq!(machine.key(press(VK_LMENU)), Verdict { keep: false, step: Some(Step::Cancel) });
        assert!(!machine.is_open());
        // The Alt+Tab that goes with it begins as any other, though the release of the old Tab was lost as well.
        assert_eq!(machine.key(later(with_alt(VK_TAB))), Verdict { keep: true, step: Some(BEGIN) });
    }

    #[test]
    fn a_second_alt_or_the_repeat_of_one_changes_nothing_while_it_is_open() {
        let mut machine = Machine::default();
        machine.key(with_alt(VK_TAB));
        assert_eq!(machine.key(Press { repeat: true, ..with_alt(VK_LMENU) }), PASS);
        assert_eq!(machine.key(with_alt(VK_RMENU)), PASS);
        assert!(machine.is_open());
    }

    #[test]
    fn a_release_without_a_press_is_ignored() {
        assert_eq!(run(&[release(VK_TAB), alt_up(), release(VK_ESCAPE)]), [PASS, PASS, PASS]);
    }

    #[test]
    fn a_held_enter_or_escape_goes_on_being_kept_after_it_has_ended_the_choice() {
        // Else the repeats would be typed into the app that has just come forward: Enter could press its default button.
        for (key, end) in [(VK_RETURN, Step::Go), (VK_ESCAPE, Step::Cancel)] {
            let mut machine = Machine::default();
            machine.key(with_alt(VK_TAB));
            assert_eq!(machine.key(with_alt(key)), Verdict { keep: true, step: Some(end) });
            assert!(!machine.is_open());
            // The system says nothing of a repeat, and the repeats come for as long as the key is held, however long.
            for time in (400..6_000).step_by(100) {
                assert_eq!(machine.key(Press { time, ..with_alt(key) }), KEPT, "{key:?} at {time}");
            }
            assert_eq!(machine.key(Press { time: 6_000, up: true, ..press(key) }), KEPT);
            assert_eq!(machine.key(press(key)), PASS, "the next press is the program's");
        }
    }

    #[test]
    fn a_press_of_a_kept_key_is_a_repeat_only_when_it_comes_soon_after_the_last() {
        let verdicts = run(&[with_alt(VK_TAB), again(VK_TAB)]);
        assert_eq!(steps(&verdicts), [BEGIN, Step::Move { back: false, repeat: true }]);
        // A press that comes after the wait of a held key, with no release between, is a new one.
        let verdicts = run(&[with_alt(VK_TAB), later(with_alt(VK_TAB))]);
        assert_eq!(steps(&verdicts), [BEGIN, FORWARD]);
        assert_eq!(verdicts[1], Verdict { keep: true, step: Some(FORWARD) });
    }

    #[test]
    fn the_time_that_wraps_round_zero_is_no_different() {
        let near_the_end = u32::MAX - 100;
        let mut machine = Machine::default();
        machine.key(Press { time: near_the_end, ..with_alt(VK_TAB) });
        let mut step = |time: u32| machine.key(Press { time, ..with_alt(VK_TAB) }).step;
        assert_eq!(step(200), Some(Step::Move { back: false, repeat: true }), "301 milliseconds later");
        assert_eq!(step(200 + 2_000), Some(FORWARD), "and 2 seconds after that, a new press");
    }

    /// Every order in which a person can press, hold and let go of six keys, up to five events long, with the keyboard as the system would
    /// describe it. Whatever the order, a key that was kept going down is kept coming up and no other is, Alt is never kept, every
    /// opening is closed once and nothing else is said outside one, and the machine is shut and has kept nothing when all is up.
    #[test]
    fn whatever_the_order_nothing_is_left_kept_or_open() {
        const KEYS: [VIRTUAL_KEY; 6] = [VK_LMENU, VK_TAB, VK_RIGHT, VK_ESCAPE, VK_LSHIFT, VK_F4];
        fn walk(machine: &mut Machine, down: &mut [bool; 6], first: &mut [Option<bool>; 6], told: &mut Vec<Step>, trail: &mut String, left: usize) {
            let all_up = down.iter().all(|d| !d);
            if all_up {
                assert!(!machine.is_open() && machine.kept.is_empty(), "{trail}");
            }
            if left == 0 {
                return;
            }
            for (at, key) in KEYS.into_iter().enumerate() {
                for repeat in if down[at] { vec![true, false] } else { vec![false] } {
                    let up = down[at] && !repeat;
                    // As the system says it: a key that was kept is never noted, so it never repeats; one that went by does.
                    let noted = repeat && first[at] != Some(true);
                    let time = 10 * (5 - left) as u32;
                    let press = Press { up, repeat: noted, time, left_alt: down[0], shift: down[4], ..press(key) };
                    let (saved, mark, was) = (
                        (Machine { open: machine.open, kept: machine.kept.clone() }, *down, *first),
                        told.len(),
                        trail.len(),
                    );
                    trail.push_str(&format!(" {key:?}{}", if up { "^" } else if repeat { "~" } else { "v" }));
                    let verdict = machine.key(press);
                    assert!(!(verdict.keep && is_alt(key)), "Alt kept:{trail}");
                    // Kept coming up as it was going down.
                    if !up && !repeat {
                        first[at] = Some(verdict.keep);
                    } else if up {
                        assert_eq!(Some(verdict.keep), first[at], "{key:?} up:{trail}");
                    } else {
                        assert!(!verdict.keep || first[at] == Some(true), "{key:?} repeats kept though its press was not:{trail}");
                    }
                    if let Some(step) = verdict.step {
                        let opens = matches!(step, Step::Begin { .. });
                        let outside = !saved.0.open && !opens;
                        assert!(!outside, "{step:?} said outside an opening:{trail}");
                        assert!(!(opens && saved.0.open), "a second opening:{trail}");
                        told.push(step);
                    }
                    down[at] = !up;
                    walk(machine, down, first, told, trail, left - 1);
                    (machine.open, machine.kept) = (saved.0.open, saved.0.kept);
                    (*down, *first) = (saved.1, saved.2);
                    told.truncate(mark);
                    trail.truncate(was);
                }
            }
        }
        walk(&mut Machine::default(), &mut [false; 6], &mut [None; 6], &mut Vec::new(), &mut String::new(), 5);
    }

    #[test]
    fn steps_survive_the_trip_through_a_message() {
        let all = [
            Step::Begin { back: false },
            Step::Begin { back: true },
            Step::Move { back: false, repeat: false },
            Step::Move { back: true, repeat: false },
            Step::Move { back: false, repeat: true },
            Step::Move { back: true, repeat: true },
            Step::First,
            Step::Last,
            Step::Go,
            Step::Commit,
            Step::Cancel,
        ];
        for step in all {
            assert_eq!(Step::from_code(step.code()), Some(step));
            for shift in [false, true] {
                assert_eq!(unpack(pack(step, shift)), Some((step, shift)));
            }
        }
        assert_eq!(unpack(pack(Step::Cancel, true) | 1 << 9), None, "a bit that is no one's");
        assert_eq!(Step::from_code(0), None);
        assert_eq!(Step::from_code(0x1F3), None, "a number that is no step");
    }

    #[test]
    fn a_key_that_means_nothing_is_typed_for_the_first_tab_for_going_and_for_each_new_press_with_shift_held() {
        let new = Step::Move { back: true, repeat: false };
        let held = Step::Move { back: true, repeat: true };
        for shift in [false, true] {
            assert!(needs_mask(BEGIN, shift), "Alt let go alone lights the menu of the program in front");
            assert!(needs_mask(Step::Commit, shift) && needs_mask(Step::Go, shift), "the app that is gone to must be let in at the first attempt");
            assert!(!needs_mask(Step::Cancel, shift) && !needs_mask(held, shift));
        }
        for step in [new, FORWARD, Step::First, Step::Last] {
            assert!(needs_mask(step, true), "{step:?}: Alt and Shift let go would change the input language");
            assert!(!needs_mask(step, false), "{step:?}");
        }
    }

    #[test]
    fn the_cursor_goes_round_on_a_press_and_stops_at_the_end_on_a_held_key() {
        let mut cursor = Cursor::new(3, true);
        let held = Step::Move { back: false, repeat: true };
        assert!(cursor.apply(BEGIN) && cursor.at() == 1);
        assert!(cursor.apply(held) && cursor.at() == 2);
        assert!(!cursor.apply(held) && cursor.at() == 2, "held: it stops at the end");
        assert!(cursor.apply(FORWARD) && cursor.at() == 0, "a new press goes round");
        assert!(cursor.apply(Step::Move { back: true, repeat: false }) && cursor.at() == 2);
        let back_held = Step::Move { back: true, repeat: true };
        assert!(cursor.apply(back_held) && cursor.apply(back_held) && cursor.at() == 0);
        assert!(!cursor.apply(back_held), "held: it stops at the start");
        assert!(cursor.apply(Step::Last) && cursor.at() == 2);
        assert!(cursor.apply(Step::First) && cursor.at() == 0);
        assert!(!cursor.apply(Step::Commit));
    }

    #[test]
    fn the_pointer_puts_the_choice_on_an_app() {
        let mut cursor = Cursor::new(4, true);
        cursor.put(2);
        assert_eq!(cursor.at(), 2);
        cursor.put(9);
        assert_eq!(cursor.at(), 3, "never past the last");
        let mut none = Cursor::new(0, true);
        none.put(1);
        assert_eq!(none.at(), 0);
    }

    #[test]
    fn the_first_shift_tab_chooses_the_last_app_and_the_first_tab_the_one_before() {
        let mut cursor = Cursor::new(4, true);
        cursor.apply(Step::Begin { back: true });
        assert_eq!(cursor.at(), 3);
        let mut cursor = Cursor::new(4, true);
        cursor.apply(BEGIN);
        assert_eq!(cursor.at(), 1, "the one before this one");
    }

    #[test]
    fn a_cursor_over_nothing_or_one_app_stays_put() {
        for (len, front_first) in [(0, true), (1, true), (0, false), (1, false)] {
            let mut cursor = Cursor::new(len, front_first);
            for step in [BEGIN, FORWARD, Step::Last, Step::Move { back: true, repeat: false }] {
                assert!(!cursor.apply(step));
                assert_eq!(cursor.at(), 0);
            }
        }
    }

    #[test]
    fn with_no_app_in_front_the_first_tab_chooses_the_first_app_and_shift_tab_the_last() {
        // The desktop is in front, or a window of WowOS's own, or an app with all its windows put away: there is nothing to step on from.
        let mut cursor = Cursor::new(4, false);
        cursor.apply(BEGIN);
        assert_eq!(cursor.at(), 0);
        assert!(cursor.apply(FORWARD) && cursor.at() == 1, "and the next goes on as always");
        let mut cursor = Cursor::new(4, false);
        cursor.apply(Step::Begin { back: true });
        assert_eq!(cursor.at(), 3);
        assert!(cursor.apply(Step::Move { back: true, repeat: false }) && cursor.at() == 2);
    }

    fn app(id: &str, minimized: &[bool]) -> AppSnapshot {
        let meta = AppMeta { id: id.into(), name: id.into(), aumid: None, exe: None, elevated: false };
        let windows = minimized.iter().zip(1..).map(|(m, n)| WindowSnapshot { id: n, title: String::new(), minimized: *m }).collect();
        AppSnapshot { meta, attention: false, windows }
    }

    fn names(apps: &[AppSnapshot], used: &[&str]) -> Vec<String> {
        let used: Vec<String> = used.iter().map(|id| (*id).to_owned()).collect();
        order(apps, &used).into_iter().map(|at| apps[at].meta.id.clone()).collect()
    }

    #[test]
    fn the_app_used_last_comes_first_and_those_that_are_not_known_after_in_the_order_they_came() {
        let apps = [app("a", &[false]), app("b", &[false]), app("c", &[false]), app("d", &[false])];
        assert_eq!(names(&apps, &["c", "a"]), ["c", "a", "b", "d"]);
        assert_eq!(names(&apps, &[]), ["a", "b", "c", "d"]);
        assert_eq!(names(&apps, &["gone", "d", "also gone"]), ["d", "a", "b", "c"], "an app that is not running is no loss");
    }

    #[test]
    fn an_app_with_all_its_windows_minimised_comes_after_every_app_that_has_one_open() {
        let apps = [app("a", &[true, true]), app("b", &[true, false]), app("c", &[false]), app("d", &[true])];
        assert_eq!(names(&apps, &["a", "d", "b", "c"]), ["b", "c", "a", "d"], "each group keeps the order of last use");
    }

    #[test]
    fn an_app_is_one_icon_and_the_docks_own_items_are_none() {
        let apps = [app("a", &[false, false, false]), app("grid", &[false]), app("bin", &[false]), app("empty", &[])];
        assert_eq!(names(&apps, &[]), ["a"]);
    }

    #[test]
    fn touching_an_app_puts_it_first_once() {
        let mut used: Vec<String> = ["a", "b", "c"].map(String::from).to_vec();
        touch(&mut used, "c");
        assert_eq!(used, ["c", "a", "b"]);
        touch(&mut used, "c");
        touch(&mut used, "new");
        assert_eq!(used, ["new", "c", "a", "b"]);
    }
}
