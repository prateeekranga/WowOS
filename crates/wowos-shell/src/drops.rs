//! Taking what is dragged onto the dock from other programs.
//!
//! While something is dragged, the program the drag began in asks the window under the pointer what would happen if it were let
//! go now, and WAITS for the answer. So the dock's window is registered from a thread of its own (`wowos-drop`), and nothing
//! that thread does waits for the interface, except one short, limited wait at the very end ([`Host::settle`]).
//!
//! Three things can be under the pointer ([`Aim`]):
//!
//! - something that is given the paths and leaves the files where they are: an app, which opens them, or a place in the dock
//!   where a folder is to stay;
//! - a folder, Windows' own (Downloads, the Recycle Bin) or one that the person keeps in the dock: Windows has a drop handler for
//!   each, which is asked in the dock's place. It says what would happen ("Move to Downloads"), moves or copies the files, asks
//!   the person when a name is taken, and can undo it. Nothing in this program ever moves, copies or deletes a file of the
//!   person's;
//! - anything else, which takes nothing.
//!
//! What would happen is never "move" for the first of them: a program that is told its files were moved may delete them.
//!
//! Which of the three it is, the program's half says ([`Host`]): only the page knows where the icons are.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;

use windows::Win32::Foundation::{E_FAIL, HGLOBAL, HWND, POINT, POINTL, S_OK};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, DVASPECT_CONTENT, FORMATETC, IBindCtx, IDataObject, STGMEDIUM, STGMEDIUM_0, TYMED_HGLOBAL,
};
use windows::Win32::System::Ole::{
    CF_HDROP, DROPEFFECT, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_MOVE, DROPEFFECT_NONE, IDropTarget, IDropTarget_Impl, RegisterDragDrop,
    ReleaseStgMedium,
};
use windows::Win32::System::SystemServices::{MK_LBUTTON, MK_RBUTTON, MODIFIERKEYS_FLAGS};
use windows::Win32::UI::Shell::{
    BHID_SFUIObject, CFSTR_DROPDESCRIPTION, CLSID_DragDropHelper, DROPDESCRIPTION, DROPIMAGE_COPY, DROPIMAGE_INVALID, DROPIMAGETYPE,
    DragQueryFileW, HDROP, IDataObjectAsyncCapability, IDropTargetHelper, IShellItem, IShellItemArray, SHCreateItemFromParsingName,
    SHCreateShellItemArrayFromDataObject, SIGDN_FILESYSPATH,
};
use windows::core::{AgileReference, BOOL, HSTRING, Interface, PCWSTR, Ref, Result, implement};

use crate::com::OleGuard;
use crate::runloop;
use crate::util::{hwnd, take_pwstr};

// Declared here because the parts of the `windows` crate that hold them are not among the enabled ones.
windows::core::link!("user32.dll" "system" fn RegisterClipboardFormatW(name: PCWSTR) -> u32);
windows::core::link!("kernel32.dll" "system" fn GlobalAlloc(flags: u32, bytes: usize) -> HGLOBAL);
windows::core::link!("kernel32.dll" "system" fn GlobalFree(block: HGLOBAL) -> HGLOBAL);
windows::core::link!("kernel32.dll" "system" fn GlobalLock(block: HGLOBAL) -> *mut core::ffi::c_void);
windows::core::link!("kernel32.dll" "system" fn GlobalUnlock(block: HGLOBAL) -> BOOL);

/// Memory that other programs can be given.
const GMEM_MOVEABLE: u32 = 0x0002;

/// The most paths that are read. A command line does not hold as many, and the handlers of Windows' folders read the files
/// themselves.
const MOST_PATHS: usize = 1024;

/// What is being dragged, as far as it can be given to something of ours.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Load {
    /// The full paths of the files and folders, in the order of the program they come from. Empty when what is dragged has none:
    /// text, a picture from a web page, a mail.
    pub paths: Vec<String>,
    /// There were more than are read. Nothing is then given them: some of them would look like all of them.
    pub more: bool,
}

/// The words that Windows shows beside the pointer: `message` with `%1` in the place of `name`, which is set apart.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Words {
    pub message: String,
    pub name: String,
}

/// What is under the pointer, for what is being dragged.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Aim {
    /// Nothing that takes it.
    Nothing,
    /// Something that is given the paths: an app, or the dock itself. The words say what it does with them.
    Paths(Words),
    /// A folder, by its path or by its name in the shell (`shell:Downloads`).
    Folder(String),
}

/// The program's half. Every method is called on the drop thread, while another program waits: it must answer at once, except
/// for `settle`.
pub trait Host: Send + Sync {
    /// Something was dragged onto the window.
    fn enter(&self, load: Load);
    /// Where the pointer is, in pixels of the screen. Called whenever it moves and some fifteen times a second while it rests.
    /// The answer is what is there as far as is known now.
    fn over(&self, x: i32, y: i32) -> Aim;
    /// Whether what is under the pointer takes what is dragged: the answer that was given to Windows.
    fn takes(&self, yes: bool);
    /// It was dragged away again, or the drag was given up.
    fn leave(&self);
    /// It was let go here. What is at exactly this point; may take a moment, for which the other program waits.
    fn settle(&self, x: i32, y: i32) -> Aim;
    /// It was let go on what `settle` answered with, which is to be given these paths.
    fn give(&self, load: Load);
    /// It was let go on this folder: whether that may really be done. A test run says no.
    fn may_fill(&self, folder: &str) -> bool;
}

/// Registers `window` as a place to drop things, for as long as the program runs, and answers for it on a thread of its own.
/// The thread is never waited for: at the end of the program it may be in a call to another one.
pub fn listen(window: isize, host: Arc<dyn Host>) -> std::io::Result<()> {
    thread::Builder::new().name("wowos-drop".into()).spawn(move || {
        let Some(_ole) = OleGuard::new() else {
            log::warn!("drag and drop could not be set up; nothing can be dropped on the dock");
            return;
        };
        let target: IDropTarget = Target::new(window, host, picture()).into();
        // SAFETY: the window belongs to this program and lives as long as it does; Windows keeps its own reference to the
        // target, whose calls come to this thread, through the message loop below.
        if let Err(error) = unsafe { RegisterDragDrop(hwnd(window), &target) } {
            log::warn!("nothing can be dropped on the dock: {error}");
            return;
        }
        log::debug!("files can be dropped on the dock");
        runloop::run(None);
    })?;
    Ok(())
}

// What is dragged ------------------------------------------------------------------------------------

fn format_of(id: u16) -> FORMATETC {
    FORMATETC { cfFormat: id, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 }
}

/// Reads the paths of what is dragged.
pub(crate) fn read(data: &IDataObject) -> Load {
    paths_of(data).or_else(|| paths_of_items(data)).unwrap_or_default()
}

/// The paths by the plain list that almost every program gives.
fn paths_of(data: &IDataObject) -> Option<Load> {
    // SAFETY: a COM call with a valid description of what is asked for. What comes back is ours, and is given back below.
    let mut medium = unsafe { data.GetData(&format_of(CF_HDROP.0)) }.ok()?;
    // SAFETY: a list of files is asked for as a block of memory, which is what `u` holds then. Each buffer is as long as the
    // length passed says, and has room for the zero at the end.
    let load = unsafe {
        let list = HDROP(medium.u.hGlobal.0);
        let count = DragQueryFileW(list, u32::MAX, None) as usize;
        let paths = (0..count.min(MOST_PATHS) as u32)
            .map(|at| {
                let mut text = vec![0u16; DragQueryFileW(list, at, None) as usize + 1];
                let long = DragQueryFileW(list, at, Some(&mut text)) as usize;
                String::from_utf16_lossy(text.get(..long).unwrap_or_default())
            })
            .collect();
        Load { paths, more: count > MOST_PATHS }
    };
    // SAFETY: the medium was filled in by the call above and is given back once.
    unsafe { ReleaseStgMedium(&mut medium) };
    Some(load)
}

/// The paths by the shell's own list. The plain list has a limit on the length of a path that this one does not have.
fn paths_of_items(data: &IDataObject) -> Option<Load> {
    // SAFETY: COM calls with valid arguments; each string is ours to free, which `take_pwstr` does.
    unsafe {
        let items: IShellItemArray = SHCreateShellItemArrayFromDataObject(data).ok()?;
        let count = items.GetCount().ok()? as usize;
        let paths: Vec<String> = (0..count.min(MOST_PATHS) as u32)
            .filter_map(|at| items.GetItemAt(at).and_then(|item| item.GetDisplayName(SIGDN_FILESYSPATH)).ok())
            .map(|text| take_pwstr(text))
            .collect();
        // One that has no path (a file in a phone, an item of the Control Panel) cannot be given to an app, nor can the rest then.
        (paths.len() == count.min(MOST_PATHS) && count > 0).then_some(Load { paths, more: count > MOST_PATHS })
    }
}

// The words beside the pointer ------------------------------------------------------------------------

/// `text` in the space a description has for it, with a zero at the end, cut between two letters when it is too long.
fn fill(into: &mut [u16], text: &str) {
    let room = into.len().saturating_sub(1);
    let mut at = 0;
    for letter in text.chars().filter(|c| !c.is_control()) {
        let mut units = [0u16; 2];
        let units = letter.encode_utf16(&mut units);
        if at + units.len() > room {
            break;
        }
        for unit in units {
            if let Some(slot) = into.get_mut(at) {
                *slot = *unit;
            }
            at += 1;
        }
    }
}

/// What the program the drag began in is told to show: the words, or with none its own again.
fn description(words: Option<&Words>) -> DROPDESCRIPTION {
    let mut kind: DROPIMAGETYPE = DROPIMAGE_INVALID;
    let (mut message, mut insert) = ([0u16; 260], [0u16; 260]);
    if let Some(words) = words {
        kind = DROPIMAGE_COPY;
        fill(&mut message, &words.message);
        fill(&mut insert, &words.name);
    }
    DROPDESCRIPTION { r#type: kind, szMessage: message, szInsert: insert }
}

fn description_format() -> u16 {
    // SAFETY: the name is a literal. Asking for a name that is known already gives the same number again.
    unsafe { RegisterClipboardFormatW(CFSTR_DROPDESCRIPTION) as u16 }
}

/// Puts the words on what is dragged, where the program the drag began in looks for them. A program that knows nothing of
/// them shows its own pointer, which is no loss.
fn describe(data: &IDataObject, words: Option<&Words>) {
    let description = description(words);
    // SAFETY: the block is as large as what is written to it, and is written while it is locked. It goes to the data object when
    // the call succeeds, and is freed here when it does not.
    unsafe {
        let block = GlobalAlloc(GMEM_MOVEABLE, size_of::<DROPDESCRIPTION>());
        if block.0.is_null() {
            return;
        }
        let at = GlobalLock(block) as *mut DROPDESCRIPTION;
        if at.is_null() {
            GlobalFree(block);
            return;
        }
        at.write_unaligned(description);
        let _ = GlobalUnlock(block);
        let medium = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: block }, pUnkForRelease: Default::default() };
        if data.SetData(&format_of(description_format()), &medium, true).is_err() {
            GlobalFree(block);
        }
    }
}

// What would happen -------------------------------------------------------------------------------------

/// What is done with files whose paths are given to something, of what the program they come from allows. Never "move".
fn giving(allowed: DROPEFFECT) -> DROPEFFECT {
    [DROPEFFECT_COPY, DROPEFFECT_LINK].into_iter().find(|effect| allowed.0 & effect.0 != 0).unwrap_or(DROPEFFECT_NONE)
}

/// Windows' own drop handler of a folder.
fn handler_of(folder: &str) -> Result<IDropTarget> {
    // SAFETY: COM calls with valid arguments.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(folder), None::<&IBindCtx>)?;
        item.BindToHandler(None::<&IBindCtx>, &BHID_SFUIObject)
    }
}

/// These keys with the left button down. A folder's handler that is told of a drag with no button takes it for one with the right
/// button, and puts up a menu when it is let go. That is what one would hear that is asked for the first time at the very end,
/// because the pointer came to the folder just before the button went up.
fn held(keys: MODIFIERKEYS_FLAGS) -> MODIFIERKEYS_FLAGS {
    MODIFIERKEYS_FLAGS(keys.0 | MK_LBUTTON.0)
}

// Putting it there -----------------------------------------------------------------------------------------

/// How many things that were let go on a folder are not there yet.
static FILLING: AtomicUsize = AtomicUsize::new(0);

/// How many things that were let go on a folder Windows is still putting there. It does so in this process, so the process should
/// not end meanwhile: a large file would be cut off, and one that is cut off has its full size already, so nobody would notice.
pub fn filling() -> usize {
    FILLING.load(Ordering::SeqCst)
}

/// One of them. Counted for as long as it lives.
struct Filling;

impl Filling {
    fn begin() -> Filling {
        FILLING.fetch_add(1, Ordering::SeqCst);
        Filling
    }
}

impl Drop for Filling {
    fn drop(&mut self) {
        FILLING.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Something that was let go on a folder: where, how, and what the program it comes from allows.
#[derive(Clone)]
struct Letting {
    folder: String,
    keys: MODIFIERKEYS_FLAGS,
    at: POINTL,
    allowed: DROPEFFECT,
}

impl Letting {
    /// Has the folder's handler, which was told before what is over it, do its work. That is done when this returns, unless the
    /// handler was promised that the data may be read later (`promise`).
    fn go_in(&self, handler: &IDropTarget, data: &IDataObject) -> Result<DROPEFFECT> {
        let mut effect = self.allowed;
        // SAFETY: a COM call with a live data object and a pointer to a local.
        unsafe { handler.Drop(data, self.keys, self.at, &mut effect) }.map(|()| effect).inspect_err(|error| {
            log::warn!("Windows did not take what was dropped on a folder: {error}");
        })
    }

    /// The same on a thread of its own, for a program that is not kept waiting and is told when it is over.
    fn go_in_later(&self, data: AgileReference<IDataObject>, filling: Filling) -> std::io::Result<()> {
        let what = self.clone();
        thread::Builder::new().name("wowos-fill".into()).spawn(move || {
            // In this order, so that it is counted until all the rest is over, and nothing outlives OLE.
            let _filling = filling;
            let Some(_ole) = OleGuard::new() else { return };
            let data = data;
            let result = data.resolve().and_then(|data| {
                let from: IDataObjectAsyncCapability = data.cast()?;
                let done = handler_of(&what.folder).and_then(|handler| {
                    let mut effect = what.allowed;
                    // SAFETY: as above.
                    unsafe { handler.DragEnter(&data, held(what.keys), what.at, &mut effect)? };
                    what.go_in(&handler, &data)
                });
                let (code, effect) = done.map_or_else(|error| (error.code(), DROPEFFECT_NONE), |effect| (S_OK, effect));
                // SAFETY: a COM call; the operation was started before this thread was.
                unsafe { from.EndOperation(code, None, effect.0) }
            });
            if let Err(error) = result {
                log::warn!("a program could not be told what became of what was dropped on a folder: {error}");
            }
        })?;
        Ok(())
    }
}

/// The promise that the data may be read after the drag, when the program makes one, taken back for whoever asks next. None as well
/// for a program that makes it whatever it is told: that one is left to Windows' handler, which knows the promise too.
fn promise(data: &IDataObject) -> Option<IDataObjectAsyncCapability> {
    let from: IDataObjectAsyncCapability = data.cast().ok()?;
    // SAFETY: COM calls.
    let makes_it = || unsafe { from.GetAsyncMode() }.is_ok_and(|on| on.as_bool());
    let taken_back = makes_it() && unsafe { from.SetAsyncMode(false) }.is_ok() && !makes_it();
    taken_back.then_some(from)
}

/// Has Windows put what was let go into a folder. `handler` was told that it is over it, and answered `answered`. Says what the
/// program the drag began in is told.
///
/// Most programs wait until it is done, because their data is read during the call; File Explorer is one. A program that lets its
/// data be read later, as a browser does with a download, is not kept waiting: a thread of its own does the work, and the program
/// is told when it is over. Windows' handler would do that too, but it ends without a word when it has finished (seen on build
/// 26300: it notes on the data what became of the files, and never says that it is over), and it must be known here (`filling`).
/// So the handler is not shown the promise, and does its work before it returns.
fn put(what: &Letting, handler: &IDropTarget, data: &IDataObject, answered: DROPEFFECT) -> DROPEFFECT {
    let filling = Filling::begin();
    let Some(from) = promise(data) else {
        return what.go_in(handler, data).unwrap_or(DROPEFFECT_NONE);
    };
    // SAFETY: COM calls. The other handler, on the thread, is told of the drop in the place of this one.
    let started = unsafe {
        let _ = handler.DragLeave();
        AgileReference::new(data).and_then(|data| from.StartOperation(None).map(|()| data))
    };
    match started.map(|data| what.go_in_later(data, filling)) {
        // Never "moved": the program would delete its files, which are not there yet. It hears at the end what became of them.
        Ok(Ok(())) if answered == DROPEFFECT_MOVE => DROPEFFECT_NONE,
        Ok(Ok(())) => answered,
        Ok(Err(error)) => {
            log::warn!("could not start the thread that fills a folder: {error}");
            // SAFETY: a COM call; the operation was started above.
            let _ = unsafe { from.EndOperation(E_FAIL, None, DROPEFFECT_NONE.0) };
            DROPEFFECT_NONE
        }
        Err(error) => {
            log::warn!("a program did not hand over what was dropped on a folder: {error}");
            DROPEFFECT_NONE
        }
    }
}

/// A folder that what is dragged is over: its drop handler, when it has one that would hear of it.
struct Folder {
    name: String,
    handler: Option<IDropTarget>,
}

/// A drag that is over the window.
struct Drag {
    data: IDataObject,
    /// It is dragged with the right button, which asks for a menu when it is let go. The folders' menu needs a window of this
    /// thread, which it does not have: they take nothing then, rather than choosing for the person.
    right_button: bool,
    folder: Option<Folder>,
    words: Option<Words>,
}

impl Drag {
    /// Shows these words, or none; the folder's handler puts its own.
    fn say(&mut self, words: Option<Words>) {
        if self.words != words {
            describe(&self.data, words.as_ref());
            self.words = words;
        }
    }

    fn leave_folder(&mut self) {
        if let Some(Folder { handler: Some(handler), .. }) = self.folder.take() {
            // SAFETY: a COM call; the handler was entered before.
            let _ = unsafe { handler.DragLeave() };
        }
    }

    /// What the folder's handler answers. It is entered when the pointer comes to the folder, and left when it goes.
    fn over_folder(&mut self, name: String, keys: MODIFIERKEYS_FLAGS, at: &POINTL, allowed: DROPEFFECT) -> DROPEFFECT {
        if self.right_button {
            return DROPEFFECT_NONE;
        }
        let mut effect = allowed;
        if let Some(Folder { handler, .. }) = self.folder.as_ref().filter(|folder| folder.name == name) {
            // SAFETY: a COM call with a pointer to a local.
            let answered = handler.as_ref().is_some_and(|handler| unsafe { handler.DragOver(keys, *at, &mut effect) }.is_ok());
            return if answered { effect } else { DROPEFFECT_NONE };
        }
        self.leave_folder();
        // SAFETY: as above, with a live data object.
        let entered = handler_of(&name).ok().filter(|handler| unsafe { handler.DragEnter(&self.data, keys, *at, &mut effect) }.is_ok());
        let answered = entered.is_some();
        self.folder = Some(Folder { name, handler: entered });
        if answered { effect } else { DROPEFFECT_NONE }
    }

    /// What would happen for this aim, with the words that say so.
    fn answer(&mut self, aim: Aim, keys: MODIFIERKEYS_FLAGS, at: &POINTL, allowed: DROPEFFECT) -> DROPEFFECT {
        match aim {
            Aim::Folder(name) => {
                self.say(None);
                self.over_folder(name, keys, at, allowed)
            }
            Aim::Paths(words) => {
                self.leave_folder();
                let effect = giving(allowed);
                self.say((effect != DROPEFFECT_NONE).then_some(words));
                effect
            }
            Aim::Nothing => {
                self.leave_folder();
                self.say(None);
                DROPEFFECT_NONE
            }
        }
    }
}

// The target --------------------------------------------------------------------------------------------

/// What Windows calls. Everything it does is on the drop thread.
///
/// A call to another program, as every question about the data is, lets further calls in while it waits. The one program that
/// is asking waits for its answer and asks nothing more, but a second drag (a finger beside the mouse) could: it finds the drag
/// taken (`try_borrow_mut`) and is told no.
#[implement(IDropTarget)]
struct Target {
    window: isize,
    host: Arc<dyn Host>,
    /// Keeps the picture of what is dragged on the pointer while it is over this window.
    helper: Option<IDropTargetHelper>,
    drag: RefCell<Option<Drag>>,
}

/// Windows' helper that draws what is dragged. It keeps one drag for the whole program, in memory that all of its threads share
/// without a lock: two threads that use one at the same time end the program (seen in the tests, inside `DAD_DragMove`). So only the
/// drop thread has one.
fn picture() -> Option<IDropTargetHelper> {
    // SAFETY: plain creation of an object of the shell.
    unsafe { CoCreateInstance(&CLSID_DragDropHelper, None, CLSCTX_INPROC_SERVER) }.ok()
}

impl Target {
    fn new(window: isize, host: Arc<dyn Host>, helper: Option<IDropTargetHelper>) -> Target {
        Target { window, host, helper, drag: RefCell::new(None) }
    }

    fn enter(&self, data: IDataObject, keys: MODIFIERKEYS_FLAGS, at: &POINTL, allowed: DROPEFFECT) -> DROPEFFECT {
        let Ok(mut slot) = self.drag.try_borrow_mut() else { return DROPEFFECT_NONE };
        self.host.enter(read(&data));
        let drag = slot.insert(Drag { data, right_button: keys.0 & MK_RBUTTON.0 != 0, folder: None, words: None });
        let effect = drag.answer(self.host.over(at.x, at.y), keys, at, allowed);
        self.host.takes(effect != DROPEFFECT_NONE);
        if let Some(helper) = &self.helper {
            // SAFETY: a COM call with a live window and data object and a pointer to a local.
            let _ = unsafe { helper.DragEnter(HWND(self.window as *mut _), &drag.data, &POINT { x: at.x, y: at.y }, effect) };
        }
        effect
    }

    fn over(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, allowed: DROPEFFECT) -> DROPEFFECT {
        let Ok(mut slot) = self.drag.try_borrow_mut() else { return DROPEFFECT_NONE };
        let Some(drag) = slot.as_mut() else { return DROPEFFECT_NONE };
        let effect = drag.answer(self.host.over(at.x, at.y), keys, at, allowed);
        self.host.takes(effect != DROPEFFECT_NONE);
        if let Some(helper) = &self.helper {
            // SAFETY: a COM call with a pointer to a local.
            let _ = unsafe { helper.DragOver(&POINT { x: at.x, y: at.y }, effect) };
        }
        effect
    }

    fn leave(&self) {
        let Ok(mut slot) = self.drag.try_borrow_mut() else { return };
        if let Some(mut drag) = slot.take() {
            drag.leave_folder();
            drag.say(None);
        }
        if let Some(helper) = &self.helper {
            // SAFETY: a plain COM call.
            let _ = unsafe { helper.DragLeave() };
        }
        self.host.leave();
    }

    fn drop_here(&self, data: &IDataObject, keys: MODIFIERKEYS_FLAGS, at: &POINTL, allowed: DROPEFFECT) -> DROPEFFECT {
        let Ok(mut slot) = self.drag.try_borrow_mut() else { return DROPEFFECT_NONE };
        let Some(mut drag) = slot.take() else { return DROPEFFECT_NONE };
        // The buttons are up now, so which one it was is known from before.
        let aim = self.host.settle(at.x, at.y);
        let mut effect = drag.answer(aim.clone(), held(keys), at, allowed);
        if let Some(helper) = &self.helper {
            // SAFETY: a COM call with a live data object and a pointer to a local.
            let _ = unsafe { helper.Drop(data, &POINT { x: at.x, y: at.y }, effect) };
        }
        match aim {
            Aim::Paths(_) if effect != DROPEFFECT_NONE => {
                drag.say(None);
                // Asked again: a program that makes the files only when they are let go has them now.
                self.host.give(read(data));
            }
            Aim::Folder(name) if effect != DROPEFFECT_NONE => {
                let handler = drag.folder.as_ref().and_then(|folder| folder.handler.clone());
                match handler.filter(|_| self.host.may_fill(&name)) {
                    Some(handler) => {
                        // The handler hears the end of it there: it is not to be left as well.
                        drag.folder = None;
                        effect = put(&Letting { folder: name, keys, at: *at, allowed }, &handler, data, effect);
                    }
                    None => {
                        drag.leave_folder();
                        effect = DROPEFFECT_NONE;
                    }
                }
            }
            _ => {
                drag.leave_folder();
                drag.say(None);
                effect = DROPEFFECT_NONE;
            }
        }
        effect
    }
}

#[allow(non_snake_case)]
impl IDropTarget_Impl for Target_Impl {
    fn DragEnter(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // SAFETY: Windows passes a pointer to the effects that are allowed, and reads the answer there.
        unsafe { *effect = data.cloned().map_or(DROPEFFECT_NONE, |data| self.enter(data, keys, at, *effect)) };
        Ok(())
    }

    fn DragOver(&self, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // SAFETY: as above.
        unsafe { *effect = self.over(keys, at, *effect) };
        Ok(())
    }

    fn DragLeave(&self) -> Result<()> {
        self.leave();
        Ok(())
    }

    fn Drop(&self, data: Ref<IDataObject>, keys: MODIFIERKEYS_FLAGS, at: &POINTL, effect: *mut DROPEFFECT) -> Result<()> {
        // SAFETY: as above.
        unsafe { *effect = data.as_ref().map_or(DROPEFFECT_NONE, |data| self.drop_here(data, keys, at, *effect)) };
        Ok(())
    }
}

// Trying it without a pointer -----------------------------------------------------------------------------

/// One thing that happens in a rehearsed drag. The points are pixels of the screen.
#[cfg(debug_assertions)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// It is at this point for this long.
    Over(i32, i32, std::time::Duration),
    Drop(i32, i32),
    Leave,
}

/// Development builds only: makes the calls that Windows makes while files are dragged over the window and let go there, on the
/// calling thread, which must have OLE ([`OleGuard`]). What follows from those calls is as in a real drag. The answer to each step
/// as the number of its effect; for one that lasts, the last answer.
#[cfg(debug_assertions)]
pub fn rehearse(window: isize, host: Arc<dyn Host>, paths: &[String], steps: &[Step]) -> std::result::Result<Vec<u32>, u32> {
    use std::time::{Duration, Instant};

    let data = crate::open_with::data_of(paths)?;
    // Without a picture: it is not the drop thread that this runs on.
    let target = Target::new(window, host, None);
    let allowed = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);
    let mut inside = false;
    let answers = steps.iter().map(|step| match *step {
        Step::Over(x, y, time) => {
            let (until, at) = (Instant::now() + time, POINTL { x, y });
            loop {
                let answer = if inside { target.over(MK_LBUTTON, &at, allowed) } else { target.enter(data.clone(), MK_LBUTTON, &at, allowed) };
                inside = true;
                if Instant::now() >= until {
                    break answer.0;
                }
                // About as often as Windows calls while the pointer moves.
                thread::sleep(Duration::from_millis(15));
            }
        }
        Step::Drop(x, y) => {
            inside = false;
            target.drop_here(&data, MODIFIERKEYS_FLAGS(0), &POINTL { x, y }, allowed).0
        }
        Step::Leave => {
            inside = false;
            target.leave();
            DROPEFFECT_NONE.0
        }
    });
    Ok(answers.collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::{Path, PathBuf};
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use windows::Win32::Foundation::E_NOTIMPL;
    use windows::Win32::System::Com::{IAdviseSink, IDataObject_Impl, IEnumFORMATETC, IEnumSTATDATA};
    use windows::Win32::System::SystemServices::MK_CONTROL;
    use windows::Win32::UI::Shell::{BHID_DataObject, IDataObjectAsyncCapability_Impl, SHCreateShellItemArrayFromIDLists};
    use windows::core::HRESULT;

    use crate::control::ItemList;

    const ALL: DROPEFFECT = DROPEFFECT(DROPEFFECT_COPY.0 | DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0);

    /// A folder of the test's own, spelled as the Shell spells it: see `written_out`.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wowos-drops-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        crate::util::written_out(&dir)
    }

    fn file(dir: &Path, name: &str) -> String {
        let path = dir.join(name);
        std::fs::write(&path, b"x").unwrap();
        path.to_string_lossy().into_owned()
    }

    /// What the shell gives when these files are dragged out of a folder.
    fn data(paths: &[String]) -> IDataObject {
        let lists: Vec<ItemList> = paths.iter().map(|path| ItemList::of(path).unwrap()).collect();
        let pointers: Vec<_> = lists.iter().map(ItemList::as_ptr).collect();
        // SAFETY: COM calls with valid arguments.
        unsafe { SHCreateShellItemArrayFromIDLists(&pointers).unwrap().BindToHandler(None::<&IBindCtx>, &BHID_DataObject).unwrap() }
    }

    /// The words that are on what is dragged, as the program it comes from would read them.
    fn shown(data: &IDataObject) -> Option<(i32, String, String)> {
        // SAFETY: the block holds a description, which is read while it is locked.
        unsafe {
            let mut medium = data.GetData(&format_of(description_format())).ok()?;
            let at = GlobalLock(medium.u.hGlobal) as *const DROPDESCRIPTION;
            let found = at.read_unaligned();
            let _ = GlobalUnlock(medium.u.hGlobal);
            ReleaseStgMedium(&mut medium);
            let (kind, message, insert) = (found.r#type, found.szMessage, found.szInsert);
            Some((kind.0, crate::util::from_wide(&message), crate::util::from_wide(&insert)))
        }
    }

    /// A host that is told what is under the pointer and writes down what it hears.
    struct Script {
        aim: Mutex<Aim>,
        heard: Mutex<Vec<String>>,
        may_fill: bool,
    }

    impl Script {
        fn new(aim: Aim, may_fill: bool) -> Arc<Script> {
            Arc::new(Script { aim: Mutex::new(aim), heard: Mutex::new(Vec::new()), may_fill })
        }
        fn aim(&self, aim: Aim) {
            *self.aim.lock().unwrap() = aim;
        }
        fn note(&self, what: impl Into<String>) {
            self.heard.lock().unwrap().push(what.into());
        }
        fn heard(&self) -> Vec<String> {
            std::mem::take(&mut *self.heard.lock().unwrap())
        }
    }

    impl Host for Script {
        fn enter(&self, load: Load) {
            self.note(format!("enter {}", load.paths.len()));
        }
        fn over(&self, _: i32, _: i32) -> Aim {
            self.aim.lock().unwrap().clone()
        }
        fn takes(&self, yes: bool) {
            self.note(if yes { "yes" } else { "no" });
        }
        fn leave(&self) {
            self.note("leave");
        }
        fn settle(&self, x: i32, y: i32) -> Aim {
            self.note(format!("settle {x},{y}"));
            self.aim.lock().unwrap().clone()
        }
        fn give(&self, load: Load) {
            self.note(format!("give {}", load.paths.join("|")));
        }
        fn may_fill(&self, folder: &str) -> bool {
            self.note(format!("fill {folder}"));
            self.may_fill
        }
    }

    fn words(message: &str, name: &str) -> Words {
        Words { message: message.into(), name: name.into() }
    }

    fn call(target: &IDropTarget, data: Option<&IDataObject>, keys: MODIFIERKEYS_FLAGS, allowed: DROPEFFECT, what: &str) -> DROPEFFECT {
        let (at, mut effect) = (POINTL { x: 7, y: 8 }, allowed);
        // SAFETY: the calls Windows makes, made here.
        unsafe {
            match what {
                "enter" => target.DragEnter(data.unwrap(), keys, at, &mut effect),
                "over" => target.DragOver(keys, at, &mut effect),
                "leave" => target.DragLeave(),
                _ => target.Drop(data.unwrap(), keys, at, &mut effect),
            }
            .unwrap();
        }
        effect
    }

    // Reading ----------------------------------------------------------------------------------------------

    #[test]
    fn the_paths_of_what_is_dragged_are_read_in_their_order() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("read");
        let sub = dir.join("a folder");
        std::fs::create_dir_all(&sub).unwrap();
        let paths = vec![file(&dir, "zwei wörter.txt"), sub.to_string_lossy().into_owned(), file(&dir, "a.png")];
        assert_eq!(read(&data(&paths)), Load { paths: paths.clone(), more: false });
        // Both ways of reading say the same.
        assert_eq!(paths_of_items(&data(&paths)).unwrap().paths, paths);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_path_longer_than_the_plain_list_allows_is_read_too() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("long");
        let deep = std::iter::repeat_n("a folder with a name of forty characters", 7).fold(dir.clone(), |at, name| at.join(name));
        std::fs::create_dir_all(format!(r"\\?\{}", deep.display())).unwrap();
        let path = deep.join("words.txt");
        std::fs::write(format!(r"\\?\{}", path.display()), b"x").unwrap();
        let path = path.to_string_lossy().into_owned();
        assert!(path.len() > 300);
        // Windows names its folders by their short names then (`AFOLDE~1`), which every program can open. What counts is that
        // it is not lost, and is the same file.
        let load = read(&data(&[path.clone()]));
        assert_eq!(load.paths.len(), 1);
        let file = |path: &str| std::fs::canonicalize(format!(r"\\?\{path}")).unwrap();
        assert_eq!(file(&load.paths[0]), file(&path));
        let _ = std::fs::remove_dir_all(format!(r"\\?\{}", dir.display()));
    }

    #[test]
    fn no_more_than_a_thousand_paths_are_read_and_it_is_said_that_there_are_more() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("many");
        let one = ItemList::of(&file(&dir, "a.txt")).unwrap();
        let pointers = vec![one.as_ptr(); MOST_PATHS + 1];
        // SAFETY: COM calls with valid arguments.
        let of = |count: usize| -> IDataObject {
            unsafe { SHCreateShellItemArrayFromIDLists(&pointers[..count]).unwrap().BindToHandler(None::<&IBindCtx>, &BHID_DataObject).unwrap() }
        };
        let load = read(&of(MOST_PATHS));
        assert_eq!((load.paths.len(), load.more), (MOST_PATHS, false));
        let load = read(&of(MOST_PATHS + 1));
        assert_eq!((load.paths.len(), load.more), (MOST_PATHS, true));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_has_no_path_is_a_load_without_any() {
        let _ole = OleGuard::new().unwrap();
        // The Recycle Bin itself: an item of the shell, with no place on a disk.
        assert_eq!(read(&data(&["shell:RecycleBinFolder".to_owned()])), Load::default());
    }

    // The words --------------------------------------------------------------------------------------------

    #[test]
    fn the_words_are_put_on_what_is_dragged_and_taken_off_again() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("words");
        let data = data(&[file(&dir, "a.txt")]);
        describe(&data, Some(&words("Open with %1", "Notes")));
        assert_eq!(shown(&data), Some((DROPIMAGE_COPY.0, "Open with %1".into(), "Notes".into())));
        describe(&data, None);
        assert_eq!(shown(&data), Some((DROPIMAGE_INVALID.0, String::new(), String::new())));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn words_that_are_too_long_are_cut_between_two_letters_and_control_characters_are_left_out() {
        let mut space = [0u16; 6];
        fill(&mut space, "a\nb\u{7}c");
        assert_eq!(space, [97, 98, 99, 0, 0, 0]);
        // Five letters fit, and the zero.
        let mut space = [9u16; 6];
        space[5] = 0;
        fill(&mut space, "abcdefgh");
        assert_eq!(space, [97, 98, 99, 100, 101, 0]);
        // A letter that takes two places is not cut in half.
        let mut space = [0u16; 6];
        fill(&mut space, "abcd😀");
        assert_eq!(space, [97, 98, 99, 100, 0, 0]);
        fill(&mut [], "abc");
    }

    // What would happen --------------------------------------------------------------------------------------

    #[test]
    fn an_app_never_answers_that_the_files_were_moved() {
        assert_eq!(giving(ALL), DROPEFFECT_COPY);
        assert_eq!(giving(DROPEFFECT(DROPEFFECT_MOVE.0 | DROPEFFECT_LINK.0)), DROPEFFECT_LINK);
        assert_eq!(giving(DROPEFFECT_LINK), DROPEFFECT_LINK);
        assert_eq!(giving(DROPEFFECT_MOVE), DROPEFFECT_NONE);
        assert_eq!(giving(DROPEFFECT_NONE), DROPEFFECT_NONE);
        for allowed in 0..16u32 {
            assert_eq!(giving(DROPEFFECT(allowed)).0 & DROPEFFECT_MOVE.0, 0, "{allowed}");
        }
    }

    #[test]
    fn files_dropped_on_an_app_are_opened_with_it() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("app");
        let path = file(&dir, "a.txt");
        let data = data(&[path.clone()]);
        let host = Script::new(Aim::Nothing, true);
        // The one test with the picture (see `picture`).
        let target: IDropTarget = Target::new(0, host.clone(), picture()).into();
        // Over nothing first, then over the app.
        assert_eq!(call(&target, Some(&data), MK_LBUTTON, ALL, "enter"), DROPEFFECT_NONE);
        host.aim(Aim::Paths(words("Open with %1", "Notes")));
        assert_eq!(call(&target, None, MK_LBUTTON, ALL, "over"), DROPEFFECT_COPY);
        assert_eq!(shown(&data).unwrap().2, "Notes");
        assert_eq!(host.heard(), ["enter 1", "no", "yes"]);
        assert_eq!(call(&target, Some(&data), MODIFIERKEYS_FLAGS(0), ALL, "drop"), DROPEFFECT_COPY);
        assert_eq!(host.heard(), ["settle 7,8".to_owned(), format!("give {path}")]);
        // The words are gone from what was dragged, and the file is where it was.
        assert_eq!(shown(&data).unwrap().0, DROPIMAGE_INVALID.0);
        assert!(Path::new(&path).exists());
        // The drag is over: whatever comes without a new one is told no.
        assert_eq!(call(&target, None, MK_LBUTTON, ALL, "over"), DROPEFFECT_NONE);
        assert_eq!(call(&target, Some(&data), MK_LBUTTON, ALL, "drop"), DROPEFFECT_NONE);
        assert_eq!(host.heard(), Vec::<String>::new());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn what_counts_is_what_is_under_the_pointer_when_it_is_let_go() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("late");
        let data = data(&[file(&dir, "a.txt")]);
        let host = Script::new(Aim::Paths(words("Open with %1", "Notes")), true);
        let target: IDropTarget = Target::new(0, host.clone(), None).into();
        assert_eq!(call(&target, Some(&data), MK_LBUTTON, ALL, "enter"), DROPEFFECT_COPY);
        // Between the last question and the release the pointer has moved off the icon.
        host.aim(Aim::Nothing);
        host.heard();
        assert_eq!(call(&target, Some(&data), MODIFIERKEYS_FLAGS(0), ALL, "drop"), DROPEFFECT_NONE);
        assert_eq!(host.heard(), ["settle 7,8"], "nothing was given to it");
        // A program that only allows a move has nothing opened either.
        host.aim(Aim::Paths(words("Open with %1", "Notes")));
        assert_eq!(call(&target, Some(&data), MK_LBUTTON, DROPEFFECT_MOVE, "enter"), DROPEFFECT_NONE);
        assert_eq!(call(&target, Some(&data), MODIFIERKEYS_FLAGS(0), DROPEFFECT_MOVE, "drop"), DROPEFFECT_NONE);
        assert_eq!(host.heard(), ["enter 1", "no", "settle 7,8"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_drag_that_leaves_takes_its_words_with_it() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("leave");
        let data = data(&[file(&dir, "a.txt")]);
        let host = Script::new(Aim::Paths(words("Open with %1", "Notes")), true);
        let target: IDropTarget = Target::new(0, host.clone(), None).into();
        call(&target, Some(&data), MK_LBUTTON, ALL, "enter");
        assert_eq!(shown(&data).unwrap().0, DROPIMAGE_COPY.0);
        call(&target, None, MK_LBUTTON, ALL, "leave");
        assert_eq!(shown(&data).unwrap().0, DROPIMAGE_INVALID.0);
        assert_eq!(host.heard(), ["enter 1", "yes", "leave"]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_rehearsed_drag_makes_the_calls_of_a_real_one() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("rehearse");
        let path = file(&dir, "a.txt");
        let host = Script::new(Aim::Paths(words("Open with %1", "Notes")), true);
        let steps = [Step::Over(1, 2, std::time::Duration::from_millis(20)), Step::Leave, Step::Over(3, 4, std::time::Duration::ZERO), Step::Drop(3, 4)];
        let answers = rehearse(0, host.clone(), std::slice::from_ref(&path), &steps);
        assert_eq!(answers, Ok(vec![DROPEFFECT_COPY.0, 0, DROPEFFECT_COPY.0, DROPEFFECT_COPY.0]));
        let heard = host.heard();
        assert_eq!(heard.iter().filter(|line| *line == "enter 1").count(), 2, "{heard:?}");
        assert!(heard.contains(&"leave".to_owned()) && heard.ends_with(&["settle 3,4".to_owned(), format!("give {path}")]), "{heard:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    // Folders -----------------------------------------------------------------------------------------------

    #[test]
    fn windows_own_handlers_say_what_they_would_do_with_a_file() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("folders");
        let path = file(&dir, "a.txt");
        let data = data(&[path.clone()]);
        // A test run may not fill them, so the files stay where they are whatever is answered.
        let host = Script::new(Aim::Folder("shell:RecycleBinFolder".into()), false);
        let target: IDropTarget = Target::new(0, host.clone(), None).into();
        assert_eq!(call(&target, Some(&data), MK_LBUTTON, ALL, "enter"), DROPEFFECT_MOVE, "the bin takes a file away from where it was");
        assert!(!shown(&data).unwrap().1.is_empty(), "in Windows' own words");
        host.aim(Aim::Folder("shell:Downloads".into()));
        assert_ne!(call(&target, None, MK_LBUTTON, ALL, "over"), DROPEFFECT_NONE);
        // From a folder to an app, and back: the words are always those of what is under the pointer.
        host.aim(Aim::Paths(words("Open with %1", "Notes")));
        assert_eq!(call(&target, None, MK_LBUTTON, ALL, "over"), DROPEFFECT_COPY);
        assert_eq!(shown(&data), Some((DROPIMAGE_COPY.0, "Open with %1".into(), "Notes".into())));
        host.aim(Aim::Folder("shell:RecycleBinFolder".into()));
        assert_eq!(call(&target, None, MK_LBUTTON, ALL, "over"), DROPEFFECT_MOVE);
        assert_ne!(shown(&data).unwrap().1, "Open with %1");
        host.heard();
        // Let go over the bin, which this run may not fill.
        assert_eq!(call(&target, Some(&data), MODIFIERKEYS_FLAGS(0), ALL, "drop"), DROPEFFECT_NONE);
        assert_eq!(host.heard(), ["settle 7,8", "fill shell:RecycleBinFolder"]);
        assert!(Path::new(&path).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_drag_with_the_right_button_is_not_decided_for_the_person() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("right");
        let data = data(&[file(&dir, "a.txt")]);
        let host = Script::new(Aim::Folder("shell:RecycleBinFolder".into()), true);
        let target: IDropTarget = Target::new(0, host.clone(), None).into();
        assert_eq!(call(&target, Some(&data), MK_RBUTTON, ALL, "enter"), DROPEFFECT_NONE);
        assert_eq!(call(&target, None, MK_RBUTTON, ALL, "over"), DROPEFFECT_NONE);
        // The button is up when it is let go: what it was before still counts.
        assert_eq!(call(&target, Some(&data), MODIFIERKEYS_FLAGS(0), ALL, "drop"), DROPEFFECT_NONE);
        assert!(!host.heard().iter().any(|line| line.starts_with("fill")));
        // An app has only one thing to do with files: which button it was does not matter.
        host.aim(Aim::Paths(words("Open with %1", "Notes")));
        assert_eq!(call(&target, Some(&data), MK_RBUTTON, ALL, "enter"), DROPEFFECT_COPY);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_folder_windows_has_no_handler_for_takes_nothing() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("none");
        let data = data(&[file(&dir, "a.txt")]);
        let host = Script::new(Aim::Folder("shell:WowOSNoSuchFolder".into()), true);
        let target: IDropTarget = Target::new(0, host.clone(), None).into();
        assert_eq!(call(&target, Some(&data), MK_LBUTTON, ALL, "enter"), DROPEFFECT_NONE);
        assert_eq!(call(&target, None, MK_LBUTTON, ALL, "over"), DROPEFFECT_NONE);
        assert_eq!(call(&target, Some(&data), MODIFIERKEYS_FLAGS(0), ALL, "drop"), DROPEFFECT_NONE);
        assert!(!host.heard().iter().any(|line| line.starts_with("fill")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Taken by each test that lets something go into a folder, so that `filling` counts only its own.
    static FOLDERS: Mutex<()> = Mutex::new(());

    /// A real drop into a folder, in the test's own scratch folder: Windows' handler moves the file.
    #[test]
    fn what_is_dropped_on_a_folder_is_put_there_by_windows() {
        let _turn = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("fill");
        let path = file(&dir, "a.txt");
        let into = dir.join("into");
        std::fs::create_dir_all(&into).unwrap();
        let name = into.to_string_lossy().into_owned();
        let data = data(&[path.clone()]);
        let host = Script::new(Aim::Folder(name.clone()), true);
        let target: IDropTarget = Target::new(0, host.clone(), None).into();
        assert_eq!(call(&target, Some(&data), MK_LBUTTON, ALL, "enter"), DROPEFFECT_MOVE);
        call(&target, Some(&data), MODIFIERKEYS_FLAGS(0), ALL, "drop");
        assert!(into.join("a.txt").exists() && !Path::new(&path).exists());
        assert_eq!(host.heard()[2..], ["settle 7,8".to_owned(), format!("fill {name}")]);
        assert_eq!(filling(), 0, "it was done when the handler came back");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Windows' handler puts up a menu for a drag that it hears of with no button down, and would wait here until somebody chooses.
    #[test]
    fn a_folder_that_the_pointer_reached_at_the_last_moment_takes_it_without_a_question() {
        let _turn = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("last-moment");
        let path = file(&dir, "a.txt");
        let into = dir.join("into");
        std::fs::create_dir_all(&into).unwrap();
        let name = into.to_string_lossy().into_owned();
        let data = data(&[path.clone()]);
        let host = Script::new(Aim::Nothing, true);
        let target: IDropTarget = Target::new(0, host.clone(), None).into();
        assert_eq!(call(&target, Some(&data), MK_LBUTTON, ALL, "enter"), DROPEFFECT_NONE);
        host.aim(Aim::Folder(name.clone()));
        // With a key held, which still says what is wanted: Ctrl is "copy".
        call(&target, Some(&data), MK_CONTROL, ALL, "drop");
        assert!(into.join("a.txt").exists() && Path::new(&path).exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The shell's data object, with a promise that its own does not make: it may be read later.
    #[implement(IDataObject, IDataObjectAsyncCapability)]
    struct Later {
        /// Lives on the test's thread: whoever reads the data on another one waits until that thread takes messages.
        inner: AgileReference<IDataObject>,
        promised: AtomicBool,
        /// It makes the promise whatever it is told.
        stubborn: bool,
        heard: Arc<Mutex<Vec<String>>>,
    }

    impl Later {
        fn new(inner: &IDataObject, stubborn: bool) -> (IDataObject, Arc<Mutex<Vec<String>>>) {
            let heard = Arc::<Mutex<Vec<String>>>::default();
            let inner = AgileReference::new(inner).unwrap();
            (Later { inner, promised: true.into(), stubborn, heard: heard.clone() }.into(), heard)
        }
    }

    // SAFETY, for all of these: what is passed on is what was passed in.
    #[allow(non_snake_case)]
    impl IDataObject_Impl for Later_Impl {
        fn GetData(&self, format: *const FORMATETC) -> Result<STGMEDIUM> {
            unsafe { self.inner.resolve()?.GetData(format) }
        }
        fn GetDataHere(&self, format: *const FORMATETC, medium: *mut STGMEDIUM) -> Result<()> {
            unsafe { self.inner.resolve()?.GetDataHere(format, medium) }
        }
        fn QueryGetData(&self, format: *const FORMATETC) -> HRESULT {
            self.inner.resolve().map_or_else(|error| error.code(), |inner| unsafe { inner.QueryGetData(format) })
        }
        fn GetCanonicalFormatEtc(&self, from: *const FORMATETC, to: *mut FORMATETC) -> HRESULT {
            self.inner.resolve().map_or_else(|error| error.code(), |inner| unsafe { inner.GetCanonicalFormatEtc(from, to) })
        }
        fn SetData(&self, format: *const FORMATETC, medium: *const STGMEDIUM, release: BOOL) -> Result<()> {
            unsafe { self.inner.resolve()?.SetData(format, medium, release.as_bool()) }
        }
        fn EnumFormatEtc(&self, direction: u32) -> Result<IEnumFORMATETC> {
            unsafe { self.inner.resolve()?.EnumFormatEtc(direction) }
        }
        fn DAdvise(&self, _: *const FORMATETC, _: u32, _: Ref<IAdviseSink>) -> Result<u32> {
            Err(E_NOTIMPL.into())
        }
        fn DUnadvise(&self, _: u32) -> Result<()> {
            Err(E_NOTIMPL.into())
        }
        fn EnumDAdvise(&self) -> Result<IEnumSTATDATA> {
            Err(E_NOTIMPL.into())
        }
    }

    #[allow(non_snake_case)]
    impl IDataObjectAsyncCapability_Impl for Later_Impl {
        fn SetAsyncMode(&self, on: BOOL) -> Result<()> {
            self.promised.store(on.as_bool() || self.stubborn, Ordering::SeqCst);
            Ok(())
        }
        fn GetAsyncMode(&self) -> Result<BOOL> {
            Ok(self.promised.load(Ordering::SeqCst).into())
        }
        fn StartOperation(&self, _: Ref<IBindCtx>) -> Result<()> {
            self.heard.lock().unwrap().push("start".into());
            Ok(())
        }
        fn InOperation(&self) -> Result<BOOL> {
            Ok(false.into())
        }
        fn EndOperation(&self, result: HRESULT, _: Ref<IBindCtx>, effects: u32) -> Result<()> {
            self.heard.lock().unwrap().push(format!("end {:#x} {effects}", result.0));
            Ok(())
        }
    }

    /// Handles the messages of this thread until `done`, for ten seconds at most.
    fn pump_until(done: impl Fn() -> bool) -> bool {
        use windows::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};
        let until = std::time::Instant::now() + std::time::Duration::from_secs(10);
        while !done() && std::time::Instant::now() < until {
            let mut message = MSG::default();
            // SAFETY: plain calls with a pointer to a local.
            while unsafe { PeekMessageW(&mut message, None, 0, 0, PM_REMOVE) }.as_bool() {
                unsafe { DispatchMessageW(&message) };
            }
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        done()
    }

    /// What was let go on the folder "into" of `dir` by a program that lets its data be read later: what that program was told, what it
    /// heard, and whether the file is there.
    fn let_go_later(dir: &Path, bytes: &[u8], allowed: DROPEFFECT) -> (DROPEFFECT, Vec<String>, bool) {
        let path = dir.join("large.bin");
        std::fs::write(&path, bytes).unwrap();
        let into = dir.join("into");
        std::fs::create_dir_all(&into).unwrap();
        let name = into.to_string_lossy().into_owned();
        let (later, heard) = Later::new(&data(&[path.to_string_lossy().into_owned()]), false);
        let host = Script::new(Aim::Folder(name.clone()), true);
        let target: IDropTarget = Target::new(0, host.clone(), None).into();
        call(&target, Some(&later), MK_LBUTTON, allowed, "enter");
        let told = call(&target, Some(&later), MODIFIERKEYS_FLAGS(0), allowed, "drop");
        // Nothing can have been read yet: the data lives on this thread, which has taken no message since.
        assert_eq!(filling(), 1);
        assert_eq!(*heard.lock().unwrap(), ["start"]);
        assert!(pump_until(|| filling() == 0));
        assert!(std::fs::read(into.join("large.bin")).unwrap() == bytes, "it is all there");
        let heard = heard.lock().unwrap().clone();
        (told, heard, path.exists())
    }

    #[test]
    fn a_program_that_lets_its_files_be_read_later_is_not_kept_waiting_and_hears_the_end() {
        let _turn = FOLDERS.lock().unwrap_or_else(|e| e.into_inner());
        let _ole = OleGuard::new().unwrap();
        let bytes: Vec<u8> = (0..5_000_000u32).map(|at| (at / 251) as u8).collect();
        let dir = scratch("later");
        let (told, heard, there) = let_go_later(&dir, &bytes, DROPEFFECT_COPY);
        assert_eq!((told, there), (DROPEFFECT_COPY, true));
        assert_eq!(heard, ["start", "end 0x0 1"]);
        let _ = std::fs::remove_dir_all(&dir);
        // Moved: the program is not told so while the files are on their way, or it would delete them.
        let dir = scratch("later-move");
        let (told, heard, there) = let_go_later(&dir, &bytes, ALL);
        assert_eq!((told, there), (DROPEFFECT_NONE, false));
        assert!(heard.len() == 2 && heard[1].starts_with("end 0x0 "), "{heard:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_promise_that_cannot_be_taken_back_is_left_to_windows() {
        let _ole = OleGuard::new().unwrap();
        let dir = scratch("promise");
        let plain = data(&[file(&dir, "a.txt")]);
        assert!(promise(&plain).is_none(), "File Explorer's own data makes none");
        let (later, heard) = Later::new(&plain, false);
        assert!(promise(&later).is_some());
        assert!(promise(&later).is_none(), "it has been taken back");
        let (stubborn, _) = Later::new(&plain, true);
        assert!(promise(&stubborn).is_none());
        assert!(heard.lock().unwrap().is_empty(), "asking starts nothing");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
