//! Quick Preview: a look at the file that is selected in File Explorer, when Space is pressed there, or at one that a page of this program
//! lists: Search, and the newest files of Downloads.
//!
//! Whoever lists the file keeps the keyboard all the while, so the arrow keys go on choosing files there, and the preview follows. A page
//! of this program says so itself (`preview_file`) and is told when the preview has gone. For Explorer, three kinds of threads have a part
//! in this:
//!
//! - `wowos-space` holds the key (`wowos_shell::space`). It waits for nothing, or the key would be missing in every program meanwhile.
//! - `wowos-quick` takes a look: it asks Explorer what is selected, reads what is to be seen of it and tells the page. Explorer or a
//!   disk may keep it waiting, so there are up to three, and only what the newest of them has found is shown.
//! - The main thread puts the window where it belongs once the page has drawn, and puts it away.
//!
//! Anyone may have made the file, and the program's pages can start programs. So the page itself gets nothing but text, and pictures
//! that Windows made. What the web engine draws from the file (a film, a sound, a drawing, a PDF) is shown in a frame of another site,
//! which the engine runs in a process of its own (`ui/src/surfaces/quick/frame.html`). Both know the file by a word that this program made
//! up, never by its path, and the word means nothing once the preview has gone.

use std::collections::VecDeque;
use std::fs::File;
use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use wowos_shell::com::ComGuard;
use wowos_shell::contents::{self, About, Kind, Picture, Text};
use wowos_shell::explorer::{self, Selected};
use wowos_shell::files::{self, FileHit};
use wowos_shell::model::{Pane, Scheme};
use wowos_shell::pdf::{self, Paper};
use wowos_shell::space::{self, Heard, Keys};
use wowos_shell::util::{hwnd, hwnd_id};
use wowos_shell::{PxRect, control, surface};
use serde::Serialize;
use serde_json::Value;
use tauri::Emitter;
use tauri::http::{Response, StatusCode, header};
use windows::Win32::Foundation::HWND;

use crate::options::Mode;
use crate::panels::{self, Placement};
use crate::previews::on_main;
use crate::screens::Screen;
use crate::store::{Shared, lock};
use crate::{engine, finder, goodbye, newest};

/// The name of the window, and of its page.
pub const LABEL: &str = "quick";
/// The pages that list files: Search, and the window of the panels, one of which has the newest files of Downloads.
pub const SEARCH: &str = "search";
pub const PANEL: &str = "panel";
/// `http://quick.localhost/<word>` is the file that is shown, `/<word>/picture` the picture that Windows made of it, and `/<word>/frame`
/// the page that shows the file in its frame.
pub const SCHEME: &str = "quick";
const FRAME: &str = include_str!("../../ui/src/surfaces/quick/frame.html");
/// What that page may load: the file, and nothing from anywhere else.
const FRAME_POLICY: &str = "default-src 'none'; img-src 'self'; media-src 'self'; style-src 'unsafe-inline'; script-src 'unsafe-inline'";
/// A drawing may have a script in it. It would not run where drawings are shown, and with this nowhere else either.
const FILE_POLICY: &str = "default-src 'none'; style-src 'unsafe-inline'; sandbox";
const PDF: &str = "application/pdf";

/// How many looks may be under way.
const MOST_LOOKS: usize = 3;
/// How much of a text is shown.
const MOST_TEXT: usize = 256 * 1024;
/// A drawing or a PDF that is larger than this is not given to the web engine, which would hold all of it in memory.
const MOST_WHOLE: u64 = 64 * 1024 * 1024;
/// A film or a sound is given in pieces of this size, as it is played.
const PIECE: u64 = 2 * 1024 * 1024;
/// How many pieces may be read at the same time.
const MOST_READS: usize = 8;
/// A window that could not be made so many times is not tried again.
const MOST_FAILURES: u32 = 3;
/// How many files the words are kept for: the one that is shown, and one that is on the screen until the next has been drawn.
const KEPT: usize = 3;

/// What the page is told to draw.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Show<'a> {
    token: u64,
    /// As Explorer shows it, and how many are selected with it.
    name: &'a str,
    count: u32,
    icon: String,
    kind: Kind,
    /// What Windows calls its kind.
    type_name: &'a str,
    size: Option<u64>,
    modified: Option<i64>,
    items: Option<usize>,
    /// What is in it is on this computer.
    here: bool,
    /// It asks for a password, for which the keyboard would have to be here.
    locked: bool,
    /// What is in it is still being read, and comes under another token.
    reading: bool,
    /// It can be opened from here, with this app if its name is known. Not when that would run it.
    opens: bool,
    app: Option<&'a str>,
    /// How large the picture in the file is, in its own pixels.
    pixels: Option<(u32, u32)>,
    picture: Option<Drawn>,
    /// The address of the frame that shows the file itself, and whether that can be drawn larger than it says and stays sharp.
    frame: Option<String>,
    grows: bool,
    text: Option<&'a str>,
    /// The text goes on after what is shown.
    more: bool,
    /// The pane it was opened with, flat: `scheme`, `material` and `step`.
    #[serde(flatten)]
    pane: Pane,
    room: Room,
}

/// The picture that Windows made: where it is, and how large in CSS pixels when a pixel of it is one of the display's.
#[derive(Clone, Debug, PartialEq, Serialize)]
struct Drawn {
    url: String,
    width: f64,
    height: f64,
}

/// The room there is for the preview, CSS pixels.
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
struct Room {
    width: f64,
    height: f64,
}

/// What a look has found so far.
struct Found {
    /// How it is called in Explorer, and how many are selected.
    name: String,
    count: u32,
    hit: FileHit,
    /// None where it cannot be asked, as for something that has just gone.
    about: Option<About>,
    app: Option<String>,
    /// The web engine shows the file itself, and takes it for this.
    mime: Option<&'static str>,
    /// It asks for a password.
    locked: bool,
    reading: bool,
    pixels: Option<(u32, u32)>,
    picture: Option<Arc<Picture>>,
    text: Option<Text>,
}

impl Found {
    /// What is known of it without looking into it. `itself`: the web engine may show the file itself, if it can.
    /// Needs COM on the calling thread.
    fn new(item: Selected, itself: bool) -> Found {
        let hit = files::hit_at(&item.path, item.folder);
        let about = contents::about(&hit.path, hit.folder).ok();
        let mut mime = about.as_ref().filter(|_| itself).and_then(|about| mime_of(&hit, about));
        // The engine would ask for the password, or say that it cannot open the file, on a page of its own.
        let paper = if mime == Some(PDF) { pdf::look(&hit.path).unwrap_or(Paper::Other) } else { Paper::Open };
        mime = mime.filter(|_| paper == Paper::Open);
        let locked = paper == Paper::Locked;
        let app = if hit.folder || hit.runs { None } else { contents::app_for(&hit.ext) };
        let mut found = Found { name: item.name, count: item.count, hit, about, app, mime, locked, reading: false, pixels: None, picture: None, text: None };
        found.reading = found.here()
            && match found.kind() {
                Kind::Folder => false,
                // Its cover, if it has one.
                Kind::Sound => true,
                _ => mime.is_none() && !locked,
            };
        found
    }

    fn kind(&self) -> Kind {
        self.about.as_ref().map_or(if self.hit.folder { Kind::Folder } else { Kind::Other }, |about| about.kind)
    }

    fn here(&self) -> bool {
        self.about.as_ref().is_some_and(|about| about.here)
    }

    /// Reads what is in it, which may take a moment. `most` is how large a picture of it may be, either way.
    fn read(&mut self, most: u32) {
        self.reading = false;
        match self.kind() {
            Kind::Folder => {}
            Kind::Text => self.text = contents::text(&self.hit.path, MOST_TEXT).ok().flatten(),
            // Of anything else Windows may have a picture.
            kind => {
                self.picture = contents::picture(&self.hit.path, most).map(Arc::new);
                if let (Kind::Picture, Some(picture)) = (kind, &self.picture) {
                    self.pixels = contents::dimensions(&self.hit.path, (picture.width, picture.height));
                }
            }
        }
    }

    fn served(&self, word: String) -> Served {
        // A sound whose cover is still being looked for would begin to play now, and once more a moment later.
        let mime = self.mime.filter(|_| !self.reading);
        Served { word, picture: self.picture.clone(), file: mime.map(|mime| (self.hit.path.clone(), mime)) }
    }
}

/// What the web engine is to take a file for, if it is one that it can show, and hold.
fn mime_of(hit: &FileHit, about: &About) -> Option<&'static str> {
    let (kind, mime) = contents::kind_by_name(&hit.ext).filter(|(kind, _)| *kind == about.kind && about.here)?;
    let in_pieces = matches!(kind, Kind::Video | Kind::Sound);
    mime.filter(|_| in_pieces || about.size.is_some_and(|size| size <= MOST_WHOLE))
}

/// What the web engine can have of a file that is shown.
#[derive(Clone)]
struct Served {
    word: String,
    picture: Option<Arc<Picture>>,
    file: Option<(String, &'static str)>,
}

impl Served {
    /// The address of the frame that shows the file itself.
    fn frame(&self, kind: Kind, scheme: Scheme) -> Option<String> {
        let (_, mime) = self.file.as_ref()?;
        if *mime == PDF {
            // The engine has a page of its own for these. Without its tools, among which are saving and printing.
            return Some(format!("{}#toolbar=0&navpanes=0", address(&self.word)));
        }
        let kind = match kind {
            Kind::Drawing => "drawing",
            Kind::Sound => "sound",
            _ => "video",
        };
        let scheme = if scheme == Scheme::Dark { "dark" } else { "light" };
        Some(format!("{}/frame?{kind}&{scheme}", address(&self.word)))
    }
}

fn address(word: &str) -> String {
    format!("http://{SCHEME}.localhost/{word}")
}

/// A piece of a file, or all of it.
#[derive(Debug, PartialEq, Eq)]
pub struct Piece {
    mime: &'static str,
    bytes: Vec<u8>,
    /// Its first byte, its last one, and how many the file has, when only a part was asked for.
    part: Option<(u64, u64, u64)>,
}

/// What becomes of a question for a file.
#[derive(Debug, PartialEq, Eq)]
pub enum Answer {
    Piece(Piece),
    /// The file has only so many bytes, and the part begins after them.
    PastTheEnd(u64),
    Missing,
}

impl Answer {
    fn whole(mime: &'static str, bytes: Vec<u8>) -> Answer {
        Answer::Piece(Piece { mime, bytes, part: None })
    }

    /// In the words of the web.
    pub fn respond(self) -> Response<Vec<u8>> {
        let empty = |status| Response::builder().status(status);
        // Kept nowhere: what is in it is the person's own, and the address means nothing the next time.
        let made = match self {
            Answer::Missing => empty(StatusCode::NOT_FOUND).body(Vec::new()),
            Answer::PastTheEnd(size) => {
                empty(StatusCode::RANGE_NOT_SATISFIABLE).header(header::CONTENT_RANGE, format!("bytes */{size}")).body(Vec::new())
            }
            Answer::Piece(Piece { mime, bytes, part }) => {
                let mut response = empty(if part.is_some() { StatusCode::PARTIAL_CONTENT } else { StatusCode::OK })
                    .header(header::CONTENT_TYPE, mime)
                    .header(header::CACHE_CONTROL, "no-store")
                    .header(header::X_CONTENT_TYPE_OPTIONS, "nosniff")
                    .header(header::ACCEPT_RANGES, "bytes");
                if let Some((first, last, size)) = part {
                    response = response.header(header::CONTENT_RANGE, format!("bytes {first}-{last}/{size}"));
                }
                response = match mime {
                    "text/html" => response.header(header::CONTENT_SECURITY_POLICY, FRAME_POLICY),
                    // The engine's page for it would not run.
                    PDF => response,
                    _ => response.header(header::CONTENT_SECURITY_POLICY, FILE_POLICY),
                };
                response.body(bytes)
            }
        };
        made.unwrap_or_default()
    }
}

/// What is shown, or about to be: from Space until it is put away.
struct Open {
    /// Which opening this is.
    number: u64,
    /// The look that has last said something. What an earlier one has to say comes too late.
    look: u64,
    /// The number of what the page was last sent.
    token: u64,
    item: Selected,
    /// The display it is on, the part of it that the menu bar and the dock leave to windows, and its scale.
    display: PxRect,
    area: PxRect,
    scale: f64,
    /// What the glass was when it was opened. It stays so from file to file and while it is shown, whatever the theme or the glass becomes
    /// meanwhile: it is the pane of every show, and the picture behind it, which is kept in `placed`, is cut for it.
    pane: Pane,
    /// Where it is on the screen, and the address of the glass behind it.
    placed: Option<(PxRect, Option<String>)>,
    /// The page that lists the file. None when Explorer does.
    lister: Option<Lister>,
}

impl Open {
    fn new(number: u64, look: u64, item: Selected, screen: &Screen, lister: Option<Lister>, pane: Pane) -> Open {
        let (display, area) = (screen.display.bounds, screen.layout.room.common(&screen.display.work));
        Open { number, look, token: 0, item, display, area, scale: screen.display.scale, pane, placed: None, lister }
    }
}

/// A page of this program that lists files and has one of them shown.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lister {
    /// Its label: `search`, or `panel` for the newest files of Downloads.
    pub page: &'static str,
    pub window: isize,
    /// The page's own number for what it has asked for last. When the preview has gone it is told this number, and so knows whether it has
    /// asked for something else since.
    pub ask: f64,
}

#[derive(Default)]
struct Record {
    /// The native window, 0 until it is made, which is when it is first needed.
    window: isize,
    making: bool,
    failures: u32,
    /// The page has loaded and is listening.
    loaded: bool,
    /// What the page is told when it says so, and the scale it draws that at.
    unsent: Option<(Value, f64)>,
    open: Option<Open>,
    /// The opening that was put away last, until its window has gone: its page fades first (`goodbye.rs`).
    fading: Option<u64>,
    /// The newest first.
    served: VecDeque<Served>,
}

impl Record {
    /// The page that has opened what is shown, if it was this one.
    fn from_page(&self, page: &str) -> Option<(u64, Lister)> {
        let open = self.open.as_ref()?;
        open.lister.filter(|lister| lister.page == page).map(|lister| (open.number, lister))
    }

    /// Notes that a page shows this file from now on. `number` is that of the look at it, and `opening` that of the opening if this is one.
    /// Returns whether a look is needed: not when it is the file that is shown already.
    fn list(&mut self, number: u64, opening: u64, lister: Lister, item: &Selected, screen: &Screen, pane: Pane) -> bool {
        if let Some(open) = &mut self.open {
            open.lister = Some(lister);
            let another = open.item != *item;
            if another {
                (open.look, open.item) = (number, item.clone());
            }
            return another;
        }
        self.open = Some(Open::new(opening, number, item.clone(), screen, Some(lister), pane));
        true
    }

    /// The opening with this number has faded: whether the window is to be hidden now, which it is unless something has been opened since. Then the
    /// window is that one's.
    fn end_goodbye(&mut self, number: u64) -> bool {
        self.fading.take_if(|fading| *fading == number).is_some() && self.open.is_none()
    }
}

/// What a look is for.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Why {
    /// Space was pressed in this window of Explorer.
    Space(isize),
    /// Something else may be selected in it, since this opening.
    Moved(isize, u64),
    /// A page of this program lists this file, and wants it shown.
    Listed(Selected),
    /// The web engine cannot show the file that the page was sent under this token.
    Refused(u64),
    /// A test says what is selected.
    #[cfg(debug_assertions)]
    Test(String),
}

/// The looks that are under way, and the newest that has to wait until one of them is over.
#[derive(Default)]
struct Looks {
    under_way: usize,
    next: Option<(u64, Why)>,
}

/// When a look is taken.
#[derive(Debug, PartialEq, Eq)]
enum Turn {
    Now(u64, Why),
    /// When another is over, unless a newer one comes before that.
    Later,
    /// Too many are under way, and by the time one is over nobody would know what Space was for.
    Never,
}

impl Looks {
    fn begin(&mut self, number: u64, why: Why) -> Turn {
        if self.under_way < MOST_LOOKS {
            self.under_way += 1;
            return Turn::Now(number, why);
        }
        if matches!(why, Why::Space(_)) {
            return Turn::Never;
        }
        self.next = Some((number, why));
        Turn::Later
    }

    /// One is over. Returns the one that has waited, which takes its place.
    fn end(&mut self) -> Option<(u64, Why)> {
        let next = self.next.take();
        self.under_way -= usize::from(next.is_none());
        next
    }
}

#[derive(Default)]
pub struct Quick {
    record: Mutex<Record>,
    looks: Mutex<Looks>,
    keys: Keys,
    /// There is a thread that holds the key.
    holding: AtomicBool,
    /// The last number given to a look, an opening or something the page was sent.
    last: AtomicU64,
    /// How many pieces are being read.
    reads: AtomicUsize,
    /// Makes the words. Nobody can work one out.
    words: RandomState,
    /// How often it was opened, how many looks there were, and how often Space was given back to Explorer. For the report.
    opened: AtomicU64,
    looked: AtomicU64,
    passed: AtomicU64,
}

impl Quick {
    fn next(&self) -> u64 {
        self.last.fetch_add(1, Ordering::Relaxed) + 1
    }

    /// The native window, once it is made.
    pub fn window(&self) -> Option<HWND> {
        Some(lock(&self.record).window).filter(|window| *window != 0).map(hwnd)
    }

    pub fn is_open(&self) -> bool {
        lock(&self.record).open.is_some()
    }

    /// For the report.
    pub fn line(&self) -> String {
        let count = |number: &AtomicU64| number.load(Ordering::Relaxed);
        let (opened, looks, passed) = (count(&self.opened), count(&self.looked), count(&self.passed));
        let holding = self.holding.load(Ordering::SeqCst);
        let record = lock(&self.record);
        let (loaded, open) = (record.loaded, record.open.is_some());
        format!("quick holding={holding} listening={loaded} opened={opened} looks={looks} passed-on={passed} open={open}")
    }

    /// Sees to it that the key is held while the setting says so. Not in safe mode, which takes no key. For the look thread.
    pub fn fit(&self, shared: &Arc<Shared>) {
        let wanted = shared.options.mode != Mode::Safe && shared.quick_preview_on() && lock(&self.record).failures < MOST_FAILURES;
        if !wanted {
            if self.holding.load(Ordering::SeqCst) {
                self.let_go();
                self.close(shared);
            }
            return;
        }
        // One that is just giving the key back is seen to at the next look.
        if self.holding.swap(true, Ordering::SeqCst) {
            return;
        }
        let holder = shared.clone();
        let started = thread::Builder::new().name("wowos-space".into()).spawn(move || {
            space::run(&holder.quick.keys, |heard| holder.quick.hear(&holder, heard));
            holder.quick.holding.store(false, Ordering::SeqCst);
        });
        if let Err(error) = started {
            log::warn!("quick: no thread to hold the key ({error})");
            self.holding.store(false, Ordering::SeqCst);
        }
    }

    /// Gives the key back.
    pub fn let_go(&self) {
        self.keys.stop();
    }

    /// What comes from the list of files. On the thread that holds the key, so nothing here waits.
    fn hear(&self, shared: &Arc<Shared>, heard: Heard) {
        // What a page has opened is none of Explorer's business.
        let opening = lock(&self.record).open.as_ref().filter(|open| open.lister.is_none()).map(|open| open.number);
        match (heard, opening) {
            (Heard::Space(window), None) => self.ask(shared, Why::Space(window)),
            (Heard::Moved(window), Some(opening)) => self.ask(shared, Why::Moved(window, opening)),
            (_, Some(opening)) => self.close_one(shared, opening),
            (_, None) => {}
        }
    }

    /// Shows a file that a page of this program lists. Main thread.
    pub fn show_listed(&self, shared: &Arc<Shared>, lister: Lister, hit: FileHit) {
        // One that Explorer has opened is not carried on by a page: the keys are held for it there.
        let other = lock(&self.record).open.as_ref().filter(|open| open.lister.is_none_or(|other| other.page != lister.page)).map(|open| open.number);
        if let Some(other) = other {
            self.put_away(shared, other);
        }
        let Some(screen) = shared.screen_of(hwnd(lister.window)) else { return };
        let item = Selected { name: hit.name, path: hit.path, folder: hit.folder, count: 1 };
        let (number, opening) = (self.next(), self.next());
        let mut needed = false;
        let note = || {
            let mut record = lock(&self.record);
            let opens = record.open.is_none();
            needed = record.list(number, opening, lister, &item, &screen, shared.pane());
            self.opened.fetch_add(u64::from(opens), Ordering::Relaxed);
        };
        // The list may be about to go, and must not leave its preview behind. While it is there its end has not come yet, and that end
        // puts away what is noted here ([`Quick::close_listed`]).
        if lister.page == PANEL {
            shared.panels.while_open(newest::KIND, note);
        } else {
            shared.overlays.while_shown(lister.page, note);
        }
        if needed {
            self.ask_as(shared, number, Why::Listed(item));
        }
    }

    /// Puts away what this page has opened: it wants that, or what it lists goes. From any thread.
    pub fn close_listed(&self, shared: &Shared, page: &str) {
        let opening = lock(&self.record).from_page(page);
        if let Some((number, _)) = opening {
            self.close_one(shared, number);
        }
    }

    /// The page that lists what is shown.
    pub fn lister(&self) -> Option<&'static str> {
        lock(&self.record).open.as_ref()?.lister.map(|lister| lister.page)
    }

    /// A page has lost the keyboard. If a click in the preview that it has opened took it there, the page gets it back and is not left:
    /// that is what this returns.
    pub fn gives_back(&self, page: &str) -> bool {
        let (preview, lister) = {
            let record = lock(&self.record);
            let Some((_, lister)) = record.from_page(page).filter(|_| record.window != 0) else { return false };
            (hwnd(record.window), hwnd(lister.window))
        };
        if !surface::is_foreground(preview) {
            return false;
        }
        log::debug!("{page}: a click in the preview took the keyboard; given back");
        control::activate(lister);
        // That has brought the page's window in front.
        surface::raise(preview);
        true
    }

    /// Has someone take a look. Waits for nothing.
    fn ask(&self, shared: &Arc<Shared>, why: Why) {
        self.ask_as(shared, self.next(), why);
    }

    fn ask_as(&self, shared: &Arc<Shared>, number: u64, why: Why) {
        let turn = lock(&self.looks).begin(number, why);
        let (number, why) = match turn {
            Turn::Now(number, why) => (number, why),
            Turn::Later => return,
            Turn::Never => return self.pass_on(),
        };
        let looker = shared.clone();
        let started = thread::Builder::new().name("wowos-quick".into()).spawn(move || {
            let _com = ComGuard::apartment();
            let mut now = Some((number, why));
            while let Some((number, why)) = now {
                looker.quick.look(&looker, number, &why);
                now = lock(&looker.quick.looks).end();
            }
        });
        if let Err(error) = started {
            log::warn!("quick: no thread to take a look ({error})");
            lock(&self.looks).end();
        }
    }

    /// There is nothing to show, so Explorer is to have the key after all.
    fn pass_on(&self) {
        self.passed.fetch_add(1, Ordering::Relaxed);
        self.keys.pass_on();
    }

    /// Finds out what is selected and shows it. On a thread of its own, which may have to wait at every step.
    fn look(&self, shared: &Arc<Shared>, number: u64, why: &Why) {
        self.looked.fetch_add(1, Ordering::Relaxed);
        let item = match why {
            Why::Listed(item) => Some(item.clone()),
            Why::Refused(_) => self.again(number, why),
            _ => self.find(shared, number, why),
        };
        let Some(item) = item else { return };
        let mut found = Found::new(item, !matches!(why, Why::Refused(_)));
        // The rest may take a moment, and meanwhile the page can say what is coming.
        let Some(room) = self.tell(shared, number, &found) else { return };
        if found.reading {
            found.read(room.width().max(room.height()).unsigned_abs());
            self.tell(shared, number, &found);
        }
    }

    /// Asks Explorer what is selected. None when it is not to be shown, or is shown already.
    fn find(&self, shared: &Arc<Shared>, number: u64, why: &Why) -> Option<Selected> {
        let item = match why {
            Why::Space(window) | Why::Moved(window, _) => explorer::selected(hwnd(*window)).unwrap_or_default(),
            Why::Listed(_) | Why::Refused(_) => None,
            #[cfg(debug_assertions)]
            Why::Test(path) => test::selected(path),
        };
        let Some(item) = item else {
            match why {
                Why::Space(_) => self.pass_on(),
                // The file has gone, or the person has clicked beside it.
                Why::Moved(_, opening) => self.close_one(shared, *opening),
                _ => self.close(shared),
            }
            return None;
        };
        // While Explorer was thinking, the person may have gone on to something else.
        let still_there = |window: &isize| explorer::list_in_front().map(hwnd_id) == Some(*window);
        if matches!(why, Why::Space(window) if !still_there(window)) {
            return None;
        }
        self.begin(shared, number, why, &item).then_some(item)
    }

    /// Notes that this look has found this item. Returns whether there is anything to tell of it: not when a newer look was quicker, when
    /// the preview was put away meanwhile, or when it is what is shown already.
    fn begin(&self, shared: &Shared, number: u64, why: &Why, item: &Selected) -> bool {
        let screen = shared.screen_in_use();
        let mut record = lock(&self.record);
        if let Some(open) = &mut record.open {
            let late = number < open.look || matches!(why, Why::Moved(_, opening) if *opening != open.number);
            if late || open.lister.is_some() || open.item == *item {
                return false;
            }
            (open.look, open.item) = (number, item.clone());
            return true;
        }
        let Some(screen) = screen.filter(|_| !matches!(why, Why::Moved(..))) else { return false };
        record.open = Some(Open::new(self.next(), number, item.clone(), &screen, None, shared.pane()));
        self.opened.fetch_add(1, Ordering::Relaxed);
        self.keys.set_open(true);
        true
    }

    /// The item that the page was sent under a token, if it is still what is shown, for another look at it.
    fn again(&self, number: u64, why: &Why) -> Option<Selected> {
        let mut record = lock(&self.record);
        let open = record.open.as_mut().filter(|open| *why == Why::Refused(open.token))?;
        open.look = number;
        Some(open.item.clone())
    }

    /// Tells the page what this look has found, and returns the room there is for it. None when nobody wants to know any more: a newer
    /// look has said something, or nothing is to be shown.
    fn tell(&self, shared: &Arc<Shared>, number: u64, found: &Found) -> Option<PxRect> {
        let token = self.next();
        let served = found.served(format!("{:016x}", self.words.hash_one((&found.hit.path, token))));
        let of_this_look = |open: &&mut Open| open.look == number;
        let (area, scale, pane) = lock(&self.record).open.as_mut().filter(of_this_look).map(|open| (open.area, open.scale, open.pane))?;
        let show = show(found, &served, token, pane, area, scale);
        let (send, make) = {
            let mut record = lock(&self.record);
            record.open.as_mut().filter(of_this_look)?.token = token;
            if served.picture.is_some() || served.file.is_some() {
                record.served.push_front(served);
                record.served.truncate(KEPT);
            }
            let make = record.window == 0 && !record.making;
            record.making |= make;
            if record.loaded {
                (Some(show), make)
            } else {
                record.unsent = Some((show, scale));
                (None, make)
            }
        };
        match send {
            Some(show) => send_to_page(shared, show, scale),
            None if make => self.make(shared),
            None => {}
        }
        Some(area)
    }

    /// Makes the window, which takes a moment. On a thread that may wait.
    fn make(&self, shared: &Arc<Shared>) {
        let made = crate::create_surface(&shared.app, LABEL, false);
        {
            let mut record = lock(&self.record);
            record.making = false;
            match &made {
                Ok(window) => (record.window, record.failures) = (*window, 0),
                Err(_) => record.failures += 1,
            }
        }
        if let Err(error) = made {
            log::error!("cannot create {LABEL}: {error}");
            return self.close(shared);
        }
        // It may have been put away meanwhile. On the main thread, where it is shown and put away.
        on_main(shared, |core| {
            if !core.quick.is_open() {
                core.engine_visible(LABEL, false);
            }
        });
    }

    /// The page has loaded and is listening. One that is loaded again says so again.
    pub fn loaded(&self, shared: &Shared) {
        let unsent = {
            let mut record = lock(&self.record);
            record.loaded = true;
            record.unsent.take()
        };
        if let Some((show, scale)) = unsent {
            send_to_page(shared, show, scale);
        }
    }

    /// The page is gone and being loaded again: what is on the screen is blank, and nothing sent to it is heard.
    pub fn page_lost(&self, shared: &Shared) {
        lock(&self.record).loaded = false;
        self.close(shared);
    }

    /// The page has drawn what it was sent and says how large it is. None when that is not what is shown any more. Main thread.
    pub fn ready(&self, shared: &Shared, token: u64, width: f64, height: f64, pad: f64) -> Option<Placement> {
        let (window, content, pad, display, placed, pane) = {
            let record = lock(&self.record);
            let open = record.open.as_ref().filter(|open| open.token == token)?;
            let content = centred(open.area, panels::panel_size(width, height, open.scale, open.area));
            (hwnd(record.window), content, panels::shadow_room(pad, open.scale), open.display, open.placed.clone(), open.pane)
        };
        if let Some((_, backdrop)) = placed.filter(|(place, _)| *place == content) {
            // Going from file to file, it mostly stays as large as it is.
            return Some(Placement { backdrop });
        }
        surface::place(window, panels::grown(content, pad));
        // The one before may still be fading, with clicks going through it.
        surface::set_click_through(window, false);
        if !surface::is_visible(window) {
            // Whoever lists the file keeps the keyboard.
            surface::show(window, false);
        }
        surface::raise(window);
        let backdrop = shared.glass.backdrop(LABEL, display, content, pane);
        if let Some(open) = &mut lock(&self.record).open {
            open.placed = Some((content, backdrop.clone()));
        }
        Some(Placement { backdrop })
    }

    /// The web engine cannot show the file itself, so it is shown as one that the engine knows nothing of.
    pub fn refused(&self, shared: &Arc<Shared>, token: u64) {
        self.ask(shared, Why::Refused(token));
    }

    /// The file that the page was sent under this token, for opening it. None when something else is shown by now, or opening it would
    /// run it.
    pub fn pick(&self, token: u64) -> Option<FileHit> {
        let item = lock(&self.record).open.as_ref().filter(|open| open.token == token)?.item.clone();
        Some(files::hit_at(&item.path, item.folder)).filter(|hit| !hit.runs)
    }

    /// Puts it away, from any thread. Does nothing to one that is opened after this was called.
    pub fn close(&self, shared: &Shared) {
        let Some(number) = lock(&self.record).open.as_ref().map(|open| open.number) else { return };
        self.close_one(shared, number);
    }

    fn close_one(&self, shared: &Shared, number: u64) {
        on_main(shared, move |core| core.quick.put_away(core, number));
    }

    /// Main thread.
    fn put_away(&self, shared: &Shared, number: u64) {
        let (window, lister) = {
            let mut record = lock(&self.record);
            let Some(open) = record.open.take_if(|open| open.number == number) else { return };
            record.unsent = None;
            // The words mean nothing any more.
            record.served.clear();
            record.fading = Some(number);
            (hwnd(record.window), open.lister)
        };
        self.keys.set_open(false);
        if surface::is_visible(window) && goodbye::wanted(shared) {
            surface::set_click_through(window, true);
            let _ = shared.app.emit_to(LABEL, "quick://leave", ());
            goodbye::after(shared, move |core| core.quick.gone(core, number));
        } else {
            self.gone(shared, number);
        }
        if let Some(Lister { page, ask, .. }) = lister {
            let _ = shared.app.emit_to(page, "quick://closed", ask);
        }
    }

    /// Hides the window of the opening with this number, which has been put away. Main thread.
    fn gone(&self, shared: &Shared, number: u64) {
        let window = {
            let mut record = lock(&self.record);
            if !record.end_goodbye(number) || record.window == 0 {
                return;
            }
            hwnd(record.window)
        };
        surface::hide(window);
        surface::set_click_through(window, false);
        let _ = shared.app.emit_to(LABEL, "quick://hide", ());
        shared.engine_visible(LABEL, false);
    }

    /// Hands out what the web engine asks for (see [`SCHEME`]). `range` is the part it wants of a file. `answer` is called when it is
    /// there, on whatever thread that is.
    pub fn serve(&self, shared: &Arc<Shared>, address: &str, range: Option<String>, answer: impl FnOnce(Answer) + Send + 'static) {
        let (word, what) = address.split_once('/').unwrap_or((address, ""));
        let served = lock(&self.record).served.iter().find(|served| served.word == word).cloned();
        let (path, mime) = match (what, served) {
            ("", Some(Served { file: Some(file), .. })) => file,
            ("frame", Some(Served { file: Some(_), .. })) => return answer(Answer::whole("text/html", FRAME.into())),
            ("picture", Some(Served { picture: Some(picture), .. })) => return answer(Answer::whole(picture.mime, picture.bytes.clone())),
            _ => return answer(Answer::Missing),
        };
        if self.reads.fetch_add(1, Ordering::SeqCst) >= MOST_READS {
            self.reads.fetch_sub(1, Ordering::SeqCst);
            return answer(Answer::Missing);
        }
        // This is the main thread, and the disk may take its time.
        let reader = shared.clone();
        let started = thread::Builder::new().name("wowos-quick-read".into()).spawn(move || {
            let read = read(&path, mime, range.as_deref());
            reader.quick.reads.fetch_sub(1, Ordering::SeqCst);
            answer(read.unwrap_or(Answer::Missing));
        });
        if let Err(error) = started {
            log::warn!("quick: no thread to read with ({error})");
            self.reads.fetch_sub(1, Ordering::SeqCst);
        }
    }
}

fn send_to_page(shared: &Shared, show: Value, scale: f64) {
    // Before the page is told: it measures what it draws.
    engine::set_scale(&shared.app, LABEL, scale);
    shared.engine_visible(LABEL, true);
    let _ = shared.app.emit_to(LABEL, "quick://show", show);
}

fn show(found: &Found, served: &Served, token: u64, pane: Pane, area: PxRect, scale: f64) -> Value {
    let about = found.about.as_ref();
    let show = Show {
        token,
        name: &found.name,
        count: found.count,
        icon: finder::icon_key(found.hit.folder, &found.hit.ext),
        kind: found.kind(),
        type_name: about.map_or("", |about| &about.type_name),
        size: about.and_then(|about| about.size),
        modified: about.and_then(|about| about.modified),
        items: about.and_then(|about| about.items),
        here: about.is_none_or(|about| about.here),
        locked: found.locked,
        reading: found.reading,
        opens: !found.hit.runs,
        app: found.app.as_deref(),
        pixels: found.pixels,
        picture: found.picture.as_ref().map(|picture| Drawn {
            url: format!("{}/picture", address(&served.word)),
            width: f64::from(picture.width) / scale,
            height: f64::from(picture.height) / scale,
        }),
        frame: served.frame(found.kind(), pane.scheme),
        grows: found.mime == Some("image/svg+xml"),
        text: found.text.as_ref().map(|text| text.text.as_str()),
        more: found.text.as_ref().is_some_and(|text| text.more),
        pane,
        room: Room { width: f64::from(area.width()) / scale, height: f64::from(area.height()) / scale },
    };
    serde_json::to_value(show).unwrap_or_default()
}

/// A rectangle of this size in the middle of `area`.
fn centred(area: PxRect, (width, height): (i32, i32)) -> PxRect {
    let left = area.left + (area.width() - width) / 2;
    let top = area.top + (area.height() - height) / 2;
    PxRect::new(left, top, left + width, top + height)
}

/// Reads the part of the file that is asked for, or all of it. It can be moved or thrown away meanwhile.
fn read(path: &str, mime: &'static str, range: Option<&str>) -> io::Result<Answer> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let (from, length) = match range {
        Some(range) => match part(range, size) {
            Some(part) => part,
            None => return Ok(Answer::PastTheEnd(size)),
        },
        None if size <= MOST_WHOLE => {
            let mut bytes = Vec::with_capacity(usize::try_from(size).unwrap_or(0));
            file.take(MOST_WHOLE).read_to_end(&mut bytes)?;
            return Ok(Answer::whole(mime, bytes));
        }
        // Whoever does not say which part is wanted is told that there is more.
        None => (0, PIECE),
    };
    file.seek(SeekFrom::Start(from))?;
    let mut bytes = Vec::with_capacity(usize::try_from(length).unwrap_or(0));
    file.take(length).read_to_end(&mut bytes)?;
    Ok(match bytes.len() as u64 {
        // It has become shorter since.
        0 => Answer::PastTheEnd(size),
        read => Answer::Piece(Piece { mime, bytes, part: Some((from, from + read - 1, size)) }),
    })
}

/// Where the part begins that a `Range` header asks for, and how long it is: no more than [`PIECE`], after which the web engine asks for
/// the next. None when the file ends before it, or the header says something else.
fn part(range: &str, size: u64) -> Option<(u64, u64)> {
    let (first, last) = range.trim().strip_prefix("bytes=")?.split_once('-')?;
    let (from, to) = match (first.trim(), last.trim()) {
        ("", last) => (size.saturating_sub(last.parse().ok()?), size),
        (first, "") => (first.parse().ok()?, size),
        (first, last) => (first.parse().ok()?, last.parse::<u64>().ok()?.saturating_add(1).min(size)),
    };
    (from < to).then(|| (from, (to - from).min(PIECE)))
}

/// Development builds only: `WOWOS_QUICK_FILE=<file>` names a file that says what is selected, so that this can be tried without
/// Explorer and without the keyboard. It has a path in it, or nothing when nothing is selected, and is read each time it was written.
/// `space` or `escape` in place of a path is as if that key had been pressed in the list of files that has the keyboard.
#[cfg(debug_assertions)]
pub mod test {
    use std::time::Duration;

    use super::*;

    pub fn watch(shared: &Arc<Shared>) {
        let Some(file) = std::env::var_os("WOWOS_QUICK_FILE") else { return };
        let shared = shared.clone();
        let started = thread::Builder::new().name("wowos-quick-file".into()).spawn(move || {
            let mut last = None;
            loop {
                thread::sleep(Duration::from_millis(10));
                let now = std::fs::metadata(&file).and_then(|found| found.modified()).ok();
                if now.is_none() || now == last {
                    continue;
                }
                last = now;
                let path = std::fs::read_to_string(&file).unwrap_or_default().trim().to_owned();
                match path.as_str() {
                    "space" | "escape" => shared.quick.keys.pretend(path == "escape"),
                    _ => shared.quick.ask(&shared, Why::Test(path)),
                }
            }
        });
        if let Err(error) = started {
            log::warn!("quick: no thread for the test's file ({error})");
        }
    }

    pub fn selected(path: &str) -> Option<Selected> {
        let hit = files::hit_at(path, std::path::Path::new(path).is_dir());
        (!path.is_empty()).then(|| Selected { name: hit.name, path: hit.path, folder: hit.folder, count: 1 })
    }
}

#[cfg(test)]
mod tests {
    use wowos_shell::model::{GlassStep, Material, Panes, Settings, TextColour};
    use serde_json::json;

    use super::*;
    use crate::screens::{Screens, pretend};

    const AREA: PxRect = PxRect { left: 0, top: 35, right: 1920, bottom: 1080 };
    const PATH: &str = r"D:\Private\";

    /// A look as the worker takes it: with COM on the thread, which Windows is asked with for the names of the kind and of the app.
    fn looked(item: Selected) -> Found {
        let _com = ComGuard::apartment();
        Found::new(item, true)
    }

    /// Something that a look has found, without a file being there.
    fn found(name: &str, kind: Kind, size: u64, here: bool) -> Found {
        let mut found = looked(Selected { name: name.into(), path: format!("{PATH}{name}"), folder: kind == Kind::Folder, count: 1 });
        let about = About { kind, type_name: "A kind".into(), size: Some(size), modified: Some(1), items: None, here };
        found.mime = mime_of(&found.hit, &about);
        found.about = Some(about);
        found
    }

    fn told(found: &Found) -> Value {
        show_with(found, Pane::default())
    }

    fn show_with(found: &Found, pane: Pane) -> Value {
        let told = show(found, &found.served("00ff".into()), 7, pane, AREA, 1.25);
        assert!(!told.to_string().contains("Private"), "{told}");
        told
    }

    #[test]
    fn the_part_that_is_asked_for() {
        assert_eq!(part("bytes=0-", 1000), Some((0, 1000)));
        assert_eq!(part("bytes=0-0", 1000), Some((0, 1)));
        assert_eq!(part("bytes=100-199", 1000), Some((100, 100)));
        assert_eq!(part("bytes=900-5000", 1000), Some((900, 100)), "no further than the end");
        assert_eq!(part("bytes=-200", 1000), Some((800, 200)), "the last of it");
        assert_eq!(part("bytes=-5000", 1000), Some((0, 1000)));
        assert_eq!(part("bytes=10-", 10 * PIECE), Some((10, PIECE)), "never more than a piece");
        for nothing in ["bytes=1000-", "bytes=5-4", "bytes=-0", "bytes=", "bytes=a-b", "lines=0-1", "", "bytes=99999999999999999999-"] {
            assert_eq!(part(nothing, 1000), None, "{nothing:?}");
        }
        assert_eq!(part("bytes=0-", 0), None);
    }

    #[test]
    fn a_file_is_read_whole_or_in_part_and_can_be_thrown_away_meanwhile() {
        let path = std::env::temp_dir().join(format!("wowos-quick-{}.bin", std::process::id()));
        std::fs::write(&path, b"0123456789").expect("the file is written");
        let reading = |range| read(&path.to_string_lossy(), "video/mp4", range);
        assert_eq!(reading(None).unwrap(), Answer::whole("video/mp4", b"0123456789".to_vec()));
        assert_eq!(reading(Some("bytes=3-5")).unwrap(), Answer::Piece(Piece { mime: "video/mp4", bytes: b"345".to_vec(), part: Some((3, 5, 10)) }));
        assert_eq!(reading(Some("bytes=10-")).unwrap(), Answer::PastTheEnd(10));
        let held = File::open(&path).expect("it is there");
        assert!(std::fs::remove_file(&path).is_ok());
        drop(held);
        assert!(reading(None).is_err());
    }

    #[test]
    fn the_answers_say_what_they_are_and_are_kept_nowhere() {
        let said = |response: &Response<Vec<u8>>, name| response.headers().get(name).and_then(|value| value.to_str().ok()).unwrap_or("").to_owned();
        let part = Answer::Piece(Piece { mime: "video/mp4", bytes: b"345".to_vec(), part: Some((3, 5, 10)) }).respond();
        assert_eq!((part.status().as_u16(), said(&part, "content-range"), part.body().as_slice()), (206, "bytes 3-5/10".into(), &b"345"[..]));
        let past = Answer::PastTheEnd(10).respond();
        assert_eq!((past.status().as_u16(), said(&past, "content-range")), (416, "bytes */10".into()));
        assert_eq!(Answer::Missing.respond().status().as_u16(), 404);
        for (mime, policy) in [("text/html", FRAME_POLICY), ("image/svg+xml", FILE_POLICY), (PDF, "")] {
            let whole = Answer::whole(mime, vec![1]).respond();
            assert_eq!((whole.status().as_u16(), said(&whole, "content-type"), said(&whole, "content-security-policy")), (200, mime.into(), policy.into()));
            assert_eq!((said(&whole, "cache-control"), said(&whole, "x-content-type-options")), ("no-store".into(), "nosniff".into()));
        }
    }

    #[test]
    fn the_page_is_told_what_is_in_the_file_and_no_path() {
        let mut text = found("notes.txt", Kind::Text, 5, true);
        text.text = Some(Text { text: "hello".into(), more: true });
        let told = told(&text);
        for (key, value) in [("name", "notes.txt"), ("kind", "text"), ("typeName", "A kind"), ("icon", "ext:txt"), ("text", "hello")] {
            assert_eq!(told[key], value, "{key}");
        }
        assert_eq!((told["token"].as_u64(), told["more"].as_bool(), told["opens"].as_bool()), (Some(7), Some(true), Some(true)));
        assert!(told["frame"].is_null() && told["picture"].is_null());
        assert_eq!(told["room"], serde_json::json!({ "width": 1536.0, "height": 836.0 }));
    }

    #[test]
    fn what_is_told_has_the_pane_it_was_opened_with_flat_and_the_frame_is_for_its_text() {
        let video = found("a.mp4", Kind::Video, 1000, true);
        // With the defaults it says what it said before, and the kind of glass and its strength beside it.
        let usual = told(&video);
        assert_eq!((&usual["scheme"], &usual["material"], &usual["step"]), (&json!("dark"), &json!("liquid"), &json!("standard")));
        let light = Pane { scheme: Scheme::Light, material: Material::Frosted, step: GlassStep::Thin };
        let told = show_with(&video, light);
        assert_eq!((&told["scheme"], &told["material"], &told["step"]), (&json!("light"), &json!("frosted"), &json!("thin")));
        assert_eq!(told["frame"], "http://quick.localhost/00ff/frame?video&light");
    }

    #[test]
    fn it_keeps_the_pane_it_was_opened_with_from_file_to_file_while_the_glass_changes() {
        let screens = Screens::new(pretend(&[(1920, 1200, 1.25)]), &Settings::default(), None, |display| display.bounds);
        let (screen, mut record) = (screens.main().expect("there is one"), Record::default());
        let file = |name: &str| Selected { name: name.into(), path: format!("{PATH}{name}"), folder: false, count: 1 };
        let lister = |ask| Lister { page: SEARCH, window: 5, ask };
        let mut settings = Settings::default();
        let opened_with = Panes::of(&settings, Scheme::Dark, true).rest();
        assert!(record.list(1, 2, lister(1.0), &file("a.txt"), screen, opened_with));
        // The theme and the text change while it is shown, and the person goes on to the next file.
        settings.appearance.text = TextColour::Dark;
        let now = Panes::of(&settings, Scheme::Light, true).rest();
        assert_ne!(now, opened_with);
        assert!(record.list(3, 4, lister(2.0), &file("b.txt"), screen, now));
        let open = record.open.as_ref().expect("it is open");
        assert_eq!((open.number, open.pane), (2, opened_with), "the pane of what is open is not replaced by that of a later look");
    }

    #[test]
    fn one_that_fades_keeps_its_hands_off_the_window_of_one_that_was_opened_since() {
        let screens = Screens::new(pretend(&[(1920, 1200, 1.25)]), &Settings::default(), None, |display| display.bounds);
        let item = Selected { name: "a.txt".into(), path: format!("{PATH}a.txt"), folder: false, count: 1 };
        let lister = Lister { page: SEARCH, window: 5, ask: 1.0 };
        let mut record = Record { fading: Some(3), ..Record::default() };
        assert!(!record.end_goodbye(2), "the end of an older one");
        assert!(record.end_goodbye(3) && !record.end_goodbye(3), "its own, and once");
        // Another one is opened while it fades.
        record.fading = Some(4);
        assert!(record.list(6, 5, lister, &item, screens.main().expect("there is one"), Pane::default()));
        assert!(!record.end_goodbye(4));
        // And put away before the first has gone: the window goes at the end of the second.
        record.fading = Some(4);
        record.open = None;
        record.fading = Some(5);
        assert!(!record.end_goodbye(4) && record.end_goodbye(5));
    }

    #[test]
    fn pictures_are_told_by_their_size_on_the_display() {
        let mut photo = found("photo.jpg", Kind::Picture, 5, true);
        photo.picture = Some(Arc::new(Picture { bytes: vec![1], mime: "image/jpeg", width: 1000, height: 500 }));
        photo.pixels = Some((4000, 2000));
        let told = told(&photo);
        assert_eq!(told["picture"], serde_json::json!({ "url": "http://quick.localhost/00ff/picture", "width": 800.0, "height": 400.0 }));
        assert_eq!(told["pixels"], serde_json::json!([4000, 2000]));
        assert!(told["frame"].is_null());
    }

    #[test]
    fn what_the_web_engine_draws_itself_is_in_a_frame() {
        let frame = |name, kind| told(&found(name, kind, 1000, true))["frame"].as_str().map(str::to_owned);
        assert_eq!(frame("a.mp4", Kind::Video), Some("http://quick.localhost/00ff/frame?video&dark".into()));
        assert_eq!(frame("a.mp3", Kind::Sound), Some("http://quick.localhost/00ff/frame?sound&dark".into()));
        assert_eq!(frame("a.svg", Kind::Drawing), Some("http://quick.localhost/00ff/frame?drawing&dark".into()));
        assert_eq!(frame("a.pdf", Kind::Pdf), Some("http://quick.localhost/00ff#toolbar=0&navpanes=0".into()));
        assert_eq!((frame("a.png", Kind::Picture), frame("a.html", Kind::Text)), (None, None), "never a page that someone wrote");
        assert_eq!(told(&found("a.svg", Kind::Drawing, 1, true))["grows"], true);
        assert_eq!(told(&found("a.gif", Kind::Drawing, 1, true))["grows"], false);
    }

    #[test]
    fn the_web_engine_gets_only_what_it_can_hold() {
        let mime = |name, kind, size, here| found(name, kind, size, here).mime;
        assert_eq!(mime("a.pdf", Kind::Pdf, MOST_WHOLE, true), Some(PDF));
        assert_eq!(mime("a.pdf", Kind::Pdf, MOST_WHOLE + 1, true), None);
        assert_eq!(mime("a.mp4", Kind::Video, 50 * MOST_WHOLE, true), Some("video/mp4"), "a film comes in pieces");
        assert_eq!(mime("a.mp4", Kind::Video, 1000, false), None, "it would have to be fetched");
        // A folder that is called like a film.
        assert_eq!(mime("a.mp4", Kind::Folder, 0, true), None);
    }

    #[test]
    fn a_pdf_that_the_web_engine_could_not_show_is_not_given_to_it() {
        let path = std::env::temp_dir().join(format!("wowos-quick-{}.pdf", std::process::id()));
        let look = |contents: &str| {
            std::fs::write(&path, contents).expect("the file is written");
            let found = looked(Selected { name: "a.pdf".into(), path: path.to_string_lossy().into_owned(), folder: false, count: 1 });
            (found.kind(), found.mime, found.reading, told(&found)["locked"] == true)
        };
        assert_eq!(look("%PDF-1.7"), (Kind::Pdf, Some(PDF), false, false));
        assert_eq!(look("no paper"), (Kind::Pdf, None, true, false), "Windows is asked for a picture of it");
        assert_eq!(look("%PDF-1.7 trailer << /Encrypt << /Filter /Another >> >>"), (Kind::Pdf, None, false, true));
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn what_would_run_is_not_opened_from_here() {
        let opens = |name, kind| told(&found(name, kind, 1, true))["opens"] == true;
        assert!(!opens("setup.exe", Kind::Other));
        assert!(opens("setup.exe", Kind::Folder) && opens("notes.txt", Kind::Text));
    }

    #[test]
    fn a_file_that_has_just_gone_is_still_named() {
        let gone = looked(Selected { name: "a".into(), path: format!("{PATH}a.png"), folder: false, count: 2 });
        assert_eq!((gone.kind(), gone.reading, gone.mime), (Kind::Other, false, None));
        let told = told(&gone);
        assert_eq!((told["name"].as_str(), told["count"].as_u64(), told["here"].as_bool()), (Some("a"), Some(2), Some(true)));
    }

    #[test]
    fn the_report_has_a_line_about_it() {
        assert_eq!(Quick::default().line(), "quick holding=false listening=false opened=0 looks=0 passed-on=0 open=false");
    }

    #[test]
    fn it_is_in_the_middle() {
        assert_eq!(centred(AREA, (800, 600)), PxRect::new(560, 257, 1360, 857));
        assert_eq!(centred(AREA, (1920, 1045)), AREA);
    }

    #[test]
    fn a_page_goes_from_file_to_file_in_one_opening() {
        let screens = Screens::new(pretend(&[(1920, 1200, 1.25)]), &Settings::default(), None, |display| display.bounds);
        let (screen, mut record) = (screens.main().expect("there is one"), Record::default());
        let file = |name: &str| Selected { name: name.into(), path: format!("{PATH}{name}"), folder: false, count: 1 };
        let lister = |ask| Lister { page: SEARCH, window: 5, ask };
        assert!(record.list(1, 2, lister(1.0), &file("a.txt"), screen, Pane::default()));
        assert!(record.list(3, 4, lister(2.0), &file("b.txt"), screen, Pane::default()));
        assert!(!record.list(5, 6, lister(3.0), &file("b.txt"), screen, Pane::default()), "it is shown already");
        let open = record.open.as_ref().expect("it is open");
        assert_eq!((open.number, open.look, open.item.name.as_str()), (2, 3, "b.txt"));
        assert_eq!((open.area.top > 0, open.scale), (true, 1.25), "below the menu bar");
        assert_eq!(record.from_page(SEARCH), Some((2, lister(3.0))), "it will be told the number that it sent last");
        assert_eq!(record.from_page(PANEL), None);
        // The same file in the list of another place, or a folder of that name, is another one.
        assert!(record.list(7, 8, lister(4.0), &Selected { path: r"D:\Elsewhere\b.txt".into(), ..file("b.txt") }, screen, Pane::default()));
        assert!(record.list(9, 10, lister(5.0), &Selected { path: r"D:\Elsewhere\b.txt".into(), folder: true, ..file("b.txt") }, screen, Pane::default()));
    }

    #[test]
    fn what_explorer_has_opened_is_not_a_pages() {
        let screens = Screens::new(pretend(&[(1920, 1200, 1.0)]), &Settings::default(), None, |display| display.bounds);
        let item = Selected { name: "a".into(), path: "a".into(), folder: false, count: 1 };
        let record = Record { open: Some(Open::new(1, 2, item, screens.main().expect("there is one"), None, Pane::default())), ..Record::default() };
        assert_eq!((record.from_page(SEARCH), record.from_page(PANEL)), (None, None));
    }

    #[test]
    fn a_look_that_has_to_wait_gives_way_to_a_newer_one() {
        let mut looks = Looks::default();
        for number in 1..=3 {
            assert_eq!(looks.begin(number, Why::Moved(5, 1)), Turn::Now(number, Why::Moved(5, 1)));
        }
        assert_eq!(looks.begin(4, Why::Space(5)), Turn::Never, "Explorer gets the key");
        assert_eq!(looks.begin(5, Why::Moved(5, 1)), Turn::Later);
        assert_eq!(looks.begin(6, Why::Refused(9)), Turn::Later);
        assert_eq!((looks.end(), looks.under_way), (Some((6, Why::Refused(9))), 3), "only the newest");
        assert_eq!((looks.end(), looks.under_way), (None, 2));
        let listed = |name: &str| Why::Listed(Selected { name: name.into(), path: name.into(), folder: false, count: 1 });
        assert_eq!(looks.begin(8, listed("a")), Turn::Now(8, listed("a")));
        assert_eq!((looks.begin(9, listed("b")), looks.begin(10, listed("c"))), (Turn::Later, Turn::Later));
        assert_eq!((looks.end(), looks.end()), (Some((10, listed("c"))), None), "a page that is gone through quickly shows where it stops");
        assert_eq!(looks.begin(7, Why::Space(5)), Turn::Now(7, Why::Space(5)));
    }
}
