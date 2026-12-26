//! The pictures behind the bar, the dock and the panels.
//!
//! They are cut from copies of the wallpaper rather than from the live screen. That costs nothing while idle and never shows another
//! app's contents through the glass.
//!
//! Two things are kept apart because they cost very different amounts. The copies are made by decoding the wallpaper, which takes a good
//! part of a second, and depend only on the picture and the display. The strips behind the bar and the dock are cut from them, which takes
//! a few milliseconds, and depend on where the bar and the dock are. A change of the bar's height or of the dock's size, of the kind of
//! glass, its strength or the text on it therefore only cuts the strips again.
//!
//! There are two copies. The blurred one is what frosted glass shows, what the App Grid and All Windows lie on and what decides whether
//! the text on the bars is light or dark, so that it never changes with the kind of glass. The clear one is for liquid glass, which bends
//! what lies behind it and so needs the picture to be there: it is made together with the blurred one, held only while liquid glass is
//! chosen, and let go of as soon as frosted is chosen again. What is cut from it for a surface of liquid glass has at most
//! `wallpaper::MOST_LIQUID_PIXELS` pixels, because the graphics process of the engine keeps a large reserve for any larger picture.
//!
//! Each display has its own copies, because each can have its own picture. Displays of the same size that show the same picture share one.
//!
//! Decoding a wallpaper for its copies takes some hundreds of milliseconds at 4K, and that is not spent on the look thread once glass is up: a
//! wallpaper that changes (a slideshow, a new picture every day), or a clear copy that liquid glass is newly in need of, is made on a thread of
//! its own while the glass that is up stays as it is, and the look thread is called back to cut and publish when the copies are ready. So no
//! glass is ever made from a copy that is not the one for its kind, and what is shown goes from the old wallpaper's glass to the new one's, as
//! it did when the look thread waited; only the look thread no longer waits. The first glass of a run is made where it is asked for, since
//! nothing is shown before it.
//!
//! What the glass is to be (its kind, its strength, the text on it) is told as [`Panes`], one for each of the bars, the dock and
//! everything else that opens. A surface whose step is `solid` gets no picture, and while all three are solid the wallpaper is not
//! read at all, unless the accent is to be taken from it. What is cut is held under the limit of its strength (`glass_steps`), which is
//! what keeps text readable on glass that lets a lot through.
//!
//! A picture is asked for by its name and its number (`glass.localhost/bar?rev=7`), and the one before the newest of each name is kept, so
//! that a page that has not yet been told about the newest one is never given a picture that was cut for another pane than its own.

use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

use wowos_shell::PxRect;
use wowos_shell::displays;
use wowos_shell::glass_steps::{self, Surface};
use wowos_shell::imaging::{self, Format};
use wowos_shell::model::{self, GlassStep, GlassStrip, Material, Pane, Panes, Scheme};
use wowos_shell::places;
use wowos_shell::wallpaper::{self, GlassSource, Position, Wallpaper};

use crate::screens::{Screens, bar_label, seat_of};
use crate::store::lock;

/// Above this brightness the glass is light enough to need dark text on it.
const TO_LIGHT: f32 = 0.62;
/// Below this it needs light text again. The gap stops a borderline wallpaper from flickering.
const TO_DARK: f32 = 0.54;

/// What the copies of the wallpaper are made from. Making them again is the expensive step.
#[derive(Clone, Debug, PartialEq)]
struct SourceKey {
    picture: Option<String>,
    /// When the picture file was last written, so that a picture replaced under the same name counts.
    modified: Option<SystemTime>,
    /// How the picture sits on the display, and the colour behind it.
    arrangement: String,
    /// How large the display is. Where it is does not matter...
    size: (i32, i32),
    /// ...unless one picture goes over all of them: then this is the display, and the rectangle around all of them.
    part: Option<(PxRect, PxRect)>,
}

/// A display, and the copy that lies under what is on it.
#[derive(Clone, Debug, PartialEq)]
struct View {
    display: PxRect,
    source: SourceKey,
}

/// What the strips cut from the copies depend on. Cutting them again is cheap. All on the virtual screen.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Strips {
    /// The bars. Each is on the view of the same number.
    bars: Vec<PxRect>,
    dock: PxRect,
    /// The part of the dock that its text colour is judged on: see `shelf_zone`.
    shelf: PxRect,
    /// The number of the view that the dock is on.
    dock_on: usize,
}

impl Strips {
    fn of(screens: &Screens) -> Option<Strips> {
        let dock = screens.with_dock()?.layout;
        let bars = screens.with_bar().iter().map(|screen| screen.layout.bar).collect();
        Some(Strips { bars, dock: dock.dock, shelf: shelf_zone(dock.dock_reserved), dock_on: screens.dock_seat() })
    }
}

/// What the published strips say besides their pictures. A change of one of these publishes the strips again, and cuts no copy again.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Tints {
    /// The theme of Windows, which the text of a strip that is solid follows. None while no strip is solid, so that a change of the
    /// theme moves nothing then.
    theme: Option<Scheme>,
    /// The text that the person chose, as the scheme that goes with it.
    text: Option<Scheme>,
    material: Material,
    bar: GlassStep,
    dock: GlassStep,
}

impl Tints {
    fn of(panes: &Panes) -> Tints {
        let solid = [panes.bar, panes.dock].contains(&GlassStep::Solid);
        Tints { theme: solid.then_some(panes.theme), text: panes.text, material: panes.material, bar: panes.bar, dock: panes.dock }
    }
}

/// What the glass is made from: what it is to be made from now, or what the pages have been given.
#[derive(Clone, Debug, PartialEq)]
enum Look {
    /// Every surface is solid, because Windows has less transparency on or the person chose it: flat colours that follow the light or
    /// dark theme, for so many bars. There is no picture in this, and so the wallpaper is not even read (but for its colour, see
    /// `Glass::note_accent`).
    Plain(Tints, usize),
    /// Strips and backdrops cut from copies of the wallpaper, whichever kind of glass the tints say.
    Pictures { views: Vec<View>, strips: Strips, tints: Tints },
}

impl Look {
    /// Whether this look cuts from the clear copy: liquid glass does, and frosted glass never.
    fn wants_clear(&self) -> bool {
        matches!(self, Look::Pictures { tints, .. } if tints.material == Material::Liquid)
    }
}

/// The work a change needs, from least to most.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Work {
    Nothing,
    Plain,
    Strips,
    Everything,
}

/// How long after a picture could not be read it is read again, and how long after each try that fails again.
const FIRST_RETRY: Duration = Duration::from_secs(10);
const LATER_RETRY: Duration = Duration::from_secs(60);

/// What a copy, or the colour of the wallpaper, made from a picture that could not be read says of itself: it is only the colour of the desktop,
/// and the picture is read again when the time is up. A picture that never can be read costs one try a minute and nothing else.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Unread {
    /// How many reads in a row have not worked.
    tries: u32,
    retry_at: Instant,
}

impl Unread {
    /// The state after `tries` reads in a row that did not work, the last of them at `now`.
    fn after(tries: u32, now: Instant) -> Unread {
        Unread { tries, retry_at: now + if tries <= 1 { FIRST_RETRY } else { LATER_RETRY } }
    }

    fn due(&self, now: Instant) -> bool {
        now >= self.retry_at
    }
}

/// What a read at `now` that said `code` (why the picture could not be read, if it could not) comes to, after `failed` reads in a row that
/// did not work before it. The log is told the first time a picture fails and when it can be read again, and not at each try.
fn unread_after(code: Option<i32>, failed: u32, now: Instant) -> Option<Unread> {
    let Some(code) = code else {
        if failed > 0 {
            log::info!("the wallpaper can be read now");
        }
        return None;
    };
    // Without the path: it is often the name of a picture of the person's own.
    if failed == 0 {
        log::warn!("the wallpaper could not be read ({code:#x}): the glass has the colour of the desktop, and the picture is tried again later");
    }
    Some(Unread::after(failed + 1, now))
}

/// The copies of one wallpaper that are held.
#[derive(Clone, Debug)]
struct Held {
    /// Always there.
    blurred: Arc<GlassSource>,
    /// Only while liquid glass is in use.
    clear: Option<Arc<GlassSource>>,
    /// Set when the picture could not be read and these are only its colour.
    unread: Option<Unread>,
}

impl Held {
    /// Copies just made, after `failed` reads in a row that did not work before this one.
    fn made(blurred: Arc<GlassSource>, clear: Option<Arc<GlassSource>>, failed: u32, now: Instant) -> Held {
        let code = blurred.unread().or(clear.as_ref().and_then(|clear| clear.unread()));
        Held { blurred, clear, unread: unread_after(code, failed, now) }
    }

    /// Whether the copies serve a look at `now` as they are: the clear one is there when it is wanted, and a picture that could not be read is
    /// not tried again before its time.
    fn serves(&self, clear: bool, now: Instant) -> bool {
        (!clear || self.clear.is_some()) && self.unread.is_none_or(|unread| !unread.due(now))
    }

    /// The copy that glass of this kind shows. Liquid glass shows the blurred one for the moment that the clear one is not made yet, which
    /// is after a change of kind or of wallpaper, so that what opens then has a picture, soft but coherent, and not none.
    fn of(&self, material: Material) -> &GlassSource {
        match (material, &self.clear) {
            (Material::Liquid, Some(clear)) => clear,
            _ => &self.blurred,
        }
    }
}

/// The copies that are held, each with what it was made from.
type Copies = Vec<(SourceKey, Held)>;

/// What a thread that makes copies does when it is done: brings the look thread back (pokes it), so that the glass is cut and published now and
/// not at the next look, a second later.
pub type Waker = Arc<dyn Fn() + Send + Sync>;

/// Copies that a thread of its own has made, and how many pictures were decoded for them, which the look thread takes up at its next look.
struct Ready {
    copies: Copies,
    renders: u64,
}

/// The thread that makes copies away from the look thread: whether it is at work, and what it has made that has not been taken up.
#[derive(Default)]
struct Apart {
    making: AtomicBool,
    ready: Mutex<Option<Ready>>,
}

/// Sets `making` to false when the thread is done, however it ends: a thread that panicked would otherwise leave the glass waiting for it.
struct Making<'a>(&'a Apart);

impl Drop for Making<'_> {
    fn drop(&mut self) {
        self.0.making.store(false, Ordering::SeqCst);
    }
}

/// Whether making the copies for `views` reads the wallpaper: a view has no copy that serves, or liquid glass is wanted and its copy has no clear
/// one. The same cases in which `make_copies` decodes, which a test holds it to.
fn needs_render(held: &Copies, views: &[View], clear: bool, now: Instant) -> bool {
    views.iter().any(|view| {
        let old = copy_of(held, &view.source).filter(|have| have.unread.is_none_or(|unread| !unread.due(now)));
        old.is_none_or(|have| clear && have.clear.is_none())
    })
}

/// The copies for each view: those that are held already where there are, new ones where there are not. The clear copy is there when `clear`
/// says it is wanted and not otherwise, so that a change to frosted lets it go without a thing being decoded. Where only the clear copy is
/// missing, the picture is read for it alone; where both are, the file is opened once for both. A copy that is only the colour, because its
/// picture could not be read, is made again once `now` is past the time it set itself. With it, how many times a picture was decoded. Needs COM.
fn make_copies(views: &[View], walls: &[Wallpaper], held: &Copies, clear: bool, now: Instant) -> (Copies, u64) {
    let (mut copies, mut renders) = (Copies::new(), 0);
    for (view, wall) in views.iter().zip(walls) {
        if copy_of(&copies, &view.source).is_some() {
            continue;
        }
        let (display, desktop) = view.source.part.unwrap_or((view.display, view.display));
        let old = copy_of(held, &view.source);
        // How many reads of this picture in a row have not worked, for the wait before the next and for the log.
        let failed = old.and_then(|have| have.unread).map_or(0, |unread| unread.tries);
        let old = old.filter(|have| have.unread.is_none_or(|unread| !unread.due(now)));
        let copy = match old {
            Some(have) if have.clear.is_some() == clear => have.clone(),
            Some(have) if !clear => Held { blurred: have.blurred.clone(), clear: None, unread: have.unread },
            Some(have) => {
                renders += 1;
                let made = Arc::new(GlassSource::render_clear(wall, display, desktop));
                let unread = have.unread.or_else(|| unread_after(made.unread(), 0, now));
                Held { blurred: have.blurred.clone(), clear: Some(made), unread }
            }
            None if clear => {
                renders += 1;
                let (blurred, clear) = GlassSource::render_both(wall, display, desktop);
                Held::made(Arc::new(blurred), Some(Arc::new(clear)), failed, now)
            }
            None => {
                renders += 1;
                Held::made(Arc::new(GlassSource::render(wall, display, desktop)), None, failed, now)
            }
        };
        copies.push((view.source.clone(), copy));
    }
    (copies, renders)
}

/// Pure: which work is needed to go from what has been published, and from the copies held (`holds`, asked by what one is made from and
/// whether the clear copy is needed too), to what is wanted.
fn plan(published: Option<&Look>, holds: impl Fn(&SourceKey, bool) -> bool, wanted: &Look) -> Work {
    match wanted {
        Look::Plain(..) if published == Some(wanted) => Work::Nothing,
        Look::Plain(..) => Work::Plain,
        Look::Pictures { views, .. } if !views.iter().all(|view| holds(&view.source, wanted.wants_clear())) => Work::Everything,
        Look::Pictures { .. } if published == Some(wanted) => Work::Nothing,
        Look::Pictures { .. } => Work::Strips,
    }
}

/// The part of the dock window that the shelf's glass lies over, and so the part whose brightness
/// decides the colour of the text on it: the strip along the edge that the dock keeps for itself,
/// and of that its middle half, because the shelf is hardly ever as long as the screen. Measuring the
/// whole window would count the empty space beyond the shelf, and the corners, which the shelf does
/// not cover.
fn shelf_zone(reserved: PxRect) -> PxRect {
    if reserved.height() > reserved.width() {
        let quarter = reserved.height() / 4;
        return PxRect { top: reserved.top + quarter, bottom: reserved.bottom - quarter, ..reserved };
    }
    let quarter = reserved.width() / 4;
    PxRect { left: reserved.left + quarter, right: reserved.right - quarter, ..reserved }
}

/// The text colours of the bars and of the dock, as the pictures under them judge them: the person's own choice of the text colour
/// is put over these when a strip is published, and does not take their place here, so that the judging keeps its gap.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Schemes {
    bars: Vec<Scheme>,
    dock: Scheme,
}

/// Pure: the text colours, from how bright the glass is under each bar and under the dock's shelf
/// (`brightness` is asked for a rectangle on the view of that number), each keeping its colour inside the
/// gap between the two thresholds.
fn schemes(brightness: impl Fn(usize, PxRect) -> f32, strips: &Strips, was: &Schemes) -> Schemes {
    let bar = |(on, bar): (usize, &PxRect)| scheme_for(brightness(on, *bar), was.bars.get(on).copied().unwrap_or_default());
    Schemes { bars: strips.bars.iter().enumerate().map(bar).collect(), dock: scheme_for(brightness(strips.dock_on, strips.shelf), was.dock) }
}

fn scheme_for(brightness: f32, was: Scheme) -> Scheme {
    match was {
        Scheme::Dark if brightness > TO_LIGHT => Scheme::Light,
        Scheme::Light if brightness < TO_DARK => Scheme::Dark,
        same => same,
    }
}

fn address(name: &str, rev: u32) -> String {
    format!("http://glass.localhost/{name}?rev={rev}")
}

/// The wallpaper of each of the displays, as far as it can be read: a plain black one where it cannot.
fn read_wallpapers(displays: &[PxRect]) -> Vec<Wallpaper> {
    let black = Wallpaper { path: None, position: Position::Fill, background: (0, 0, 0) };
    wallpaper::current(displays).unwrap_or_else(|_| vec![black; displays.len()])
}

/// The colour of the wallpaper as the first view's copy has it, with what it was found from.
fn accent_of(views: &[View], copies: &Copies) -> Option<(SourceKey, Option<(u8, u8, u8)>, Option<Unread>)> {
    let view = views.first()?;
    copy_of(copies, &view.source).map(|held| (view.source.clone(), held.blurred.accent(), held.unread))
}

/// Whether `copies` show what `held` did on every view: the same copy, or a colour that stands in for a picture that could not be read,
/// made again and still no more than a colour.
fn looks_the_same(held: &Copies, copies: &Copies, views: &[View]) -> bool {
    views.iter().all(|view| match (copy_of(held, &view.source), copy_of(copies, &view.source)) {
        (Some(before), Some(now)) => Arc::ptr_eq(&before.blurred, &now.blurred) || (before.unread.is_some() && now.unread.is_some()),
        _ => false,
    })
}

/// What the copy for `display` is made from. `desktop` is the rectangle around all displays, and `modified` says when a
/// picture file was last written.
fn source_key(wall: &Wallpaper, display: PxRect, desktop: PxRect, modified: impl FnOnce(&str) -> Option<SystemTime>) -> SourceKey {
    SourceKey {
        modified: wall.path.as_deref().and_then(modified),
        picture: wall.path.clone(),
        arrangement: format!("{:?}{:?}", wall.position, wall.background),
        size: (display.width(), display.height()),
        part: (wall.position == Position::Span && desktop != display).then_some((display, desktop)),
    }
}

/// The pictures that are served under one name: the newest, and the one before it, which a page may still be asking for because it has not
/// yet been told about the newest.
#[derive(Default)]
struct Kept {
    newest: Option<(u32, Arc<Vec<u8>>)>,
    before: Option<(u32, Arc<Vec<u8>>)>,
}

impl Kept {
    /// A new picture: the one that was the newest becomes the one before, and the one before that is let go.
    fn put(&mut self, rev: u32, picture: Vec<u8>) {
        self.before = self.newest.replace((rev, Arc::new(picture)));
    }

    /// There is no new picture (the surface went solid): the page is about to be told so, and until it is it may still ask for the old one.
    fn retire(&mut self) {
        self.before = self.newest.take();
    }

    /// The picture with this number, if it is one of the two that are kept. No number is the newest.
    fn get(&self, rev: Option<u32>) -> Option<Arc<Vec<u8>>> {
        let (newest, before) = (self.newest.as_ref(), self.before.as_ref());
        match rev {
            None => newest,
            Some(rev) => newest.into_iter().chain(before).find(|(number, _)| *number == rev),
        }
        .map(|(_, picture)| picture.clone())
    }

    fn is_empty(&self) -> bool {
        self.newest.is_none() && self.before.is_none()
    }
}

#[derive(Default)]
struct Inner {
    /// What the pages have been given; nothing before the first look.
    published: Option<Look>,
    /// Dropped while the glass is plain.
    copies: Copies,
    /// Encoded pictures by name: that of a bar ("bar", "bar-2", ...), and the names of the other surfaces.
    images: HashMap<String, Kept>,
    rev: u32,
    panel_rev: u32,
    schemes: Schemes,
    /// The colour of the wallpaper on the main display, and what it was found from: none while nothing asks for it and no picture is held.
    accent: Option<(SourceKey, Option<(u8, u8, u8)>, Option<Unread>)>,
}

impl Inner {
    /// Whether the copies needed for `key` are held at `now`: the clear one too when `clear` says so, and none that is only a colour whose
    /// picture is to be read again.
    fn holds(&self, key: &SourceKey, clear: bool, now: Instant) -> bool {
        copy_of(&self.copies, key).is_some_and(|held| held.serves(clear, now))
    }

    /// Every picture that was served has no successor: the pages are about to be told that nothing is drawn from pictures.
    fn retire_all(&mut self) {
        self.images.values_mut().for_each(Kept::retire);
        self.images.retain(|_, kept| !kept.is_empty());
    }
}

/// The copies that were made from `key`.
fn copy_of<'a>(copies: &'a Copies, key: &SourceKey) -> Option<&'a Held> {
    copies.iter().find(|(made_from, _)| made_from == key).map(|(_, held)| held)
}

#[derive(Default)]
pub struct Glass {
    inner: Mutex<Inner>,
    /// The thread that makes copies while the glass that is up stays, and the way to call the look thread back from it; set at the first look.
    apart: Arc<Apart>,
    waker: OnceLock<Waker>,
    /// How often the wallpaper has been decoded for a copy, and how often strips have been cut. For the report: a change of the bar or the
    /// dock must raise the second and not the first.
    renders: AtomicU64,
    cuts: AtomicU64,
}

/// One strip, cut and encoded: `None` when Windows could not encode it.
type Cut = Option<Vec<u8>>;

/// The strips, and the text colours that go with them. A strip that is solid has no picture.
struct Cuts {
    bars: Vec<Cut>,
    dock: Cut,
    schemes: Schemes,
}

impl Glass {
    /// Looks at the wallpaper again and remakes whatever the pictures depend on that changed. Returns
    /// the new glass state in that case. Needs COM on the calling thread. `accent_wanted` says that the accent is to be the colour of the
    /// wallpaper, which is then looked for even where no surface has a picture.
    ///
    /// Only the look thread calls this. It holds the lock only to decide what to do and to put the
    /// result away; the decoding, the blur and the encoding are done with no lock held, so that the
    /// main thread, which asks for pictures and backdrops, never waits for them. What it has worked
    /// out is put away last, so that a pass that does not finish leaves things as they were.
    ///
    /// The copies of a wallpaper that has changed, or the clear copy that liquid glass newly needs, are not decoded here once glass has been
    /// published: a thread of its own makes them, the glass that is up stays until they are ready, and `waker` (asked for once, at the first
    /// look) is called when they are, so that this is called again soon. The first glass of a run is made here.
    pub fn refresh_apart(&self, screens: &Screens, panes: &Panes, accent_wanted: bool, waker: impl FnOnce() -> Waker) -> Option<model::Glass> {
        self.waker.get_or_init(waker);
        self.refresh_at(screens, panes, accent_wanted, Instant::now(), read_wallpapers, true)
    }

    /// `refresh_apart` without the thread: whatever is needed is made here, as a test wants it, and as the first glass of a run is.
    #[cfg(test)]
    pub fn refresh(&self, screens: &Screens, panes: &Panes, accent_wanted: bool) -> Option<model::Glass> {
        self.refresh_at(screens, panes, accent_wanted, Instant::now(), read_wallpapers, false)
    }

    /// `refresh` as it is with a clock of its own, for a test that cannot wait a minute.
    #[cfg(test)]
    fn refresh_from(
        &self,
        screens: &Screens,
        panes: &Panes,
        accent_wanted: bool,
        read: impl FnOnce(&[PxRect]) -> Vec<Wallpaper>,
    ) -> Option<model::Glass> {
        self.refresh_at(screens, panes, accent_wanted, Instant::now(), read, false)
    }

    /// `refresh` at the time `now`, with the wallpapers of the displays given by `read`, which is not called where nothing needs them. With
    /// `apart` the copies that are missing are made on a thread of their own wherever something is published already.
    fn refresh_at(
        &self,
        screens: &Screens,
        panes: &Panes,
        accent_wanted: bool,
        now: Instant,
        read: impl FnOnce(&[PxRect]) -> Vec<Wallpaper>,
        apart: bool,
    ) -> Option<model::Glass> {
        // The wallpaper is not looked at while every surface is solid: nothing would use it, unless its colour is wanted.
        let plain = panes.all_solid();
        let reading = !plain || accent_wanted;
        let displays = if reading { screens.bounds() } else { Vec::new() };
        let walls = if reading { read(&displays) } else { Vec::new() };
        if plain {
            self.note_accent(&displays, &walls, accent_wanted, now);
        }
        let tints = Tints::of(panes);
        let wanted = if plain {
            Look::Plain(tints, screens.with_bar().len())
        } else {
            Look::Pictures { views: views(&displays, &walls), strips: Strips::of(screens)?, tints }
        };
        let (held, was, same, shown, cut_from) = {
            let mut inner = lock(&self.inner);
            // What the thread of its own has made since the last look joins the copies, and is cut and published even where the look that is up is the
            // one that is wanted: a picture that could not be read before may be a picture now.
            let cut_from = self.take_up(&mut inner);
            let made = cut_from.is_some() && matches!(wanted, Look::Pictures { .. });
            if !made && plan(inner.published.as_ref(), |key, clear| inner.holds(key, clear, now), &wanted) == Work::Nothing {
                return None;
            }
            (inner.copies.clone(), inner.schemes.clone(), inner.published.as_ref() == Some(&wanted), inner.published.is_some(), cut_from)
        };
        let clear = wanted.wants_clear();
        Some(match wanted {
            Look::Plain(tints, bars) => self.put_plain(panes, tints, bars),
            Look::Pictures { views, strips, tints } => {
                // Something is up, and stays so until the copies for what is wanted are made: no look thread waits for the decoding.
                if apart && shown && needs_render(&held, &views, clear, now) && self.make_apart(&views, &walls, &held, clear, now) {
                    return None;
                }
                let copies = self.copies_for(&views, &walls, &held, clear, now);
                // Nothing but the time to try again has changed when a picture that could not be read still cannot be: what is shown is the
                // same colour, so it is neither cut nor published again (that would send the pages a new picture every minute for nothing).
                if same && looks_the_same(cut_from.as_ref().unwrap_or(&held), &copies, &views) {
                    let mut inner = lock(&self.inner);
                    inner.accent = accent_of(&views, &copies);
                    inner.copies = copies;
                    return None;
                }
                self.cuts.fetch_add(1, Ordering::Relaxed);
                let cuts = cut(&views, &copies, &strips, &was, panes);
                self.put_away(Made { views, strips, tints, copies, cuts }, panes)
            }
        })
    }

    /// The copies for each view, made here and now: see [`make_copies`].
    fn copies_for(&self, views: &[View], walls: &[Wallpaper], held: &Copies, clear: bool, now: Instant) -> Copies {
        let (copies, renders) = make_copies(views, walls, held, clear, now);
        self.renders.fetch_add(renders, Ordering::Relaxed);
        copies
    }

    /// Has a thread of its own make the copies for `views`, unless one is at it already, and call the look thread back when they are made.
    /// False when no thread could be started: the copies are then made where they are asked for.
    fn make_apart(&self, views: &[View], walls: &[Wallpaper], held: &Copies, clear: bool, now: Instant) -> bool {
        let Some(waker) = self.waker.get().cloned() else { return false };
        if self.apart.making.swap(true, Ordering::SeqCst) {
            return true;
        }
        let (apart, views, walls, held) = (self.apart.clone(), views.to_vec(), walls.to_vec(), held.clone());
        let spawned = thread::Builder::new().name("wowos-glass-copies".into()).spawn(move || {
            let _com = wowos_shell::com::ComGuard::apartment();
            wowos_shell::wallpaper_change::lower_priority();
            {
                let _making = Making(&apart);
                let (copies, renders) = make_copies(&views, &walls, &held, clear, now);
                *lock(&apart.ready) = Some(Ready { copies, renders });
            }
            waker();
        });
        if spawned.is_err() {
            log::warn!("the glass could not start a thread for the copies of the wallpaper; they are made on the look thread");
            self.apart.making.store(false, Ordering::SeqCst);
        }
        spawned.is_ok()
    }

    /// Takes up what the thread of its own has made: its copies join those that are held (one that was made again replaces the old), and the
    /// pictures decoded for them are counted. The copies that were held before, which the glass that is up was cut from; none when there is
    /// nothing to take up.
    fn take_up(&self, inner: &mut Inner) -> Option<Copies> {
        let ready = lock(&self.apart.ready).take()?;
        let held = inner.copies.clone();
        self.renders.fetch_add(ready.renders, Ordering::Relaxed);
        for (key, held) in ready.copies {
            match inner.copies.iter_mut().find(|(made_from, _)| *made_from == key) {
                Some(slot) => slot.1 = held,
                None => inner.copies.push((key, held)),
            }
        }
        // A copy that was made again for the picture that is up (one that could not be read, and now can) is the colour that the accent is taken from.
        if let Some(Look::Pictures { views, .. }) = &inner.published {
            inner.accent = accent_of(views, &inner.copies);
        }
        Some(held)
    }

    /// Every surface is solid: no picture, and the text follows the theme unless the person chose it.
    fn put_plain(&self, panes: &Panes, tints: Tints, bars: usize) -> model::Glass {
        let mut inner = lock(&self.inner);
        inner.rev = inner.rev.wrapping_add(1);
        inner.published = Some(Look::Plain(tints, bars));
        inner.copies.clear();
        inner.retire_all();
        inner.schemes = Schemes { bars: vec![panes.theme; bars], dock: panes.theme };
        model::Glass {
            bars: vec![GlassStrip::new(inner.rev, None, panes.bar(panes.theme)); bars],
            dock: GlassStrip::new(inner.rev, None, panes.dock(panes.theme)),
        }
    }

    /// Looks for the colour of the wallpaper while no copy is made: only the small picture is drawn for it, and only again when what it
    /// is made from has changed, or when the picture could not be read and it is time to try again. Forgets it when it is not wanted.
    /// Needs COM.
    fn note_accent(&self, displays: &[PxRect], walls: &[Wallpaper], wanted: bool, now: Instant) {
        let main = views(displays, walls).into_iter().next().zip(walls.first());
        let Some((view, wall)) = main.filter(|_| wanted) else {
            lock(&self.inner).accent = None;
            return;
        };
        // What was found before from the same source: it stands, unless it was only the colour of the desktop and the time to try again is up.
        let before = lock(&self.inner).accent.as_ref().filter(|(made_from, ..)| *made_from == view.source).map(|(_, _, unread)| *unread);
        if before.is_some_and(|unread| unread.is_none_or(|unread| !unread.due(now))) {
            return;
        }
        let failed = before.flatten().map_or(0, |unread| unread.tries);
        let (display, desktop) = view.source.part.unwrap_or((view.display, view.display));
        self.renders.fetch_add(1, Ordering::Relaxed);
        let (colour, unread) = GlassSource::accent_of_wallpaper(wall, display, desktop);
        lock(&self.inner).accent = Some((view.source, colour, unread_after(unread, failed, now)));
    }

    /// The colour of the wallpaper on the main display as the accent can take it, `#rrggbb`: none for a picture without a clear hue, and
    /// where it has not been looked for (nothing asks for it and no surface has a picture).
    pub fn wallpaper_accent(&self) -> Option<String> {
        let (red, green, blue) = lock(&self.inner).accent.as_ref().and_then(|(_, colour, _)| *colour)?;
        Some(format!("#{red:02x}{green:02x}{blue:02x}"))
    }

    /// Puts the finished work away, in one go, and answers the glass state for the pages.
    fn put_away(&self, made: Made, panes: &Panes) -> model::Glass {
        let Made { views, strips, tints, copies, cuts } = made;
        let mut inner = lock(&self.inner);
        inner.rev = inner.rev.wrapping_add(1);
        let rev = inner.rev;
        // The pictures of bars that have gone with their displays go too.
        inner.images.retain(|name, _| seat_of(name).is_none_or(|seat| seat < cuts.bars.len()));
        let mut keep = |name: String, png: Cut, pane: Pane| {
            let kept = inner.images.entry(name.clone()).or_default();
            // What was cut for this strip before is no longer what it shows, whether it has none now or a new one; a page that has not been
            // told yet may still ask for it, and has it as the one before.
            let image = match png {
                Some(png) => {
                    kept.put(rev, png);
                    Some(address(&name, rev))
                }
                None => {
                    kept.retire();
                    None
                }
            };
            if image.is_none() && pane.step != GlassStep::Solid {
                log::warn!("the glass behind the {name} could not be encoded");
            }
            GlassStrip::new(rev, image, pane)
        };
        let bars =
            cuts.bars.into_iter().zip(&cuts.schemes.bars).enumerate().map(|(seat, (png, judged))| keep(bar_label(seat), png, panes.bar(*judged))).collect();
        let dock = keep("dock".to_owned(), cuts.dock, panes.dock(cuts.schemes.dock));
        inner.images.retain(|_, kept| !kept.is_empty());
        inner.schemes = cuts.schemes;
        inner.accent = accent_of(&views, &copies);
        inner.copies = copies;
        inner.published = Some(Look::Pictures { views, strips, tints });
        model::Glass { bars, dock }
    }

    /// Cuts the picture behind something that covers `rect` on the display with the bounds `display`, both on the
    /// virtual screen, and keeps it under `name`. Returns its address, or `None` when things should be plain, which is when `pane` is
    /// solid. The picture is cut from the copy that the kind of `pane` shows and held under the limit of its strength. Needs COM, which it
    /// sets up for the calling thread if need be.
    pub fn backdrop(&self, name: &str, display: PxRect, rect: PxRect, pane: Pane) -> Option<String> {
        self.backdrop_on(name, display, rect, pane, Surface::Panel)
    }

    /// [`Glass::backdrop`] for a surface that is held in a way of its own: the App Grid, by the darkness the person chose.
    pub fn backdrop_on(&self, name: &str, display: PxRect, rect: PxRect, pane: Pane, surface: Surface) -> Option<String> {
        if pane.step == GlassStep::Solid {
            return None;
        }
        let _com = wowos_shell::com::ComGuard::apartment();
        // The copies are only looked at under the lock; cutting and encoding are not.
        let held = {
            let inner = lock(&self.inner);
            let Some(Look::Pictures { views, .. }) = &inner.published else { return None };
            // A display that has only just come, or changed its size, is not known here before the next look.
            let view = views.iter().find(|view| view.display == display).or(views.first())?;
            copy_of(&inner.copies, &view.source)?.clone()
        };
        let png = picture(&held, rect.offset(-display.left, -display.top), pane, surface)?;
        let mut inner = lock(&self.inner);
        inner.panel_rev = inner.panel_rev.wrapping_add(1);
        let rev = inner.panel_rev;
        inner.images.entry(name.to_owned()).or_default().put(rev, png);
        Some(address(name, rev))
    }

    /// The picture that was published under `name` with the number `rev`: the newest or the one before it. Any other number has none, and
    /// the page keeps what it has. No number is the newest.
    pub fn image(&self, name: &str, rev: Option<u32>) -> Option<Arc<Vec<u8>>> {
        lock(&self.inner).images.get(name)?.get(rev)
    }

    /// The picture that an address asks for, as the program's own scheme gets it: `path` is `/bar` and `query` `rev=7`. A number that is
    /// not a whole number has none, as one that is not held has none. No number at all is the newest.
    pub fn served(&self, path: &str, query: Option<&str>) -> Option<Arc<Vec<u8>>> {
        let number = query.into_iter().flat_map(|query| query.split('&')).find_map(|part| part.strip_prefix("rev="));
        let rev = match number {
            Some(number) => Some(number.parse().ok()?),
            None => None,
        };
        self.image(path.trim_start_matches('/'), rev)
    }

    /// How often the wallpaper has been decoded for copies, and how often strips have been cut. For the report.
    pub fn work_done(&self) -> (u64, u64) {
        (self.renders.load(Ordering::Relaxed), self.cuts.load(Ordering::Relaxed))
    }

    /// One line for the report: the kind of glass and its strengths, how much work was done and the sizes of the copies. No path.
    pub fn line(&self, panes: &Panes) -> String {
        let (renders, cuts) = self.work_done();
        let word = |step: GlassStep| format!("{step:?}").to_lowercase();
        let size = |copy: Option<&GlassSource>| copy.map_or_else(|| "none".to_owned(), |copy| format!("{}x{}", copy.size().0, copy.size().1));
        let inner = lock(&self.inner);
        let copies: Vec<String> = inner.copies.iter().map(|(_, held)| format!("{}+{}", size(Some(&*held.blurred)), size(held.clear.as_deref()))).collect();
        let copies = copies.join(",");
        format!(
            "glass renders={renders} cuts={cuts} kind={} bar={} dock={} rest={} copies={}",
            format!("{:?}", panes.material).to_lowercase(),
            word(panes.bar),
            word(panes.dock),
            word(panes.rest),
            if copies.is_empty() { "none" } else { copies.as_str() }
        )
    }
}

/// What lies under each of the displays, given the wallpaper of each.
fn views(displays: &[PxRect], walls: &[Wallpaper]) -> Vec<View> {
    let desktop = displays::around(displays);
    // A picture on a network place, or on a drive that may not answer, is not asked about at each look: that could wait as long as the
    // network does, and a look is made every second or so. (Windows' own copy of it, which is on this computer, is the one that is asked
    // about where there is one.)
    let modified = |picture: &str| {
        if places::remote_place(picture).is_some() {
            return None;
        }
        std::fs::metadata(picture).ok().and_then(|m| m.modified().ok())
    };
    displays.iter().zip(walls).map(|(display, wall)| View { display: *display, source: source_key(wall, *display, desktop, modified) }).collect()
}

/// What a pass of `refresh` has made, to be put away.
struct Made {
    views: Vec<View>,
    strips: Strips,
    tints: Tints,
    copies: Copies,
    cuts: Cuts,
}

/// The picture of the glass of `pane` on `surface` for `rect` of its display (physical pixels), encoded: cut from the copy that the kind
/// of glass shows (liquid glass at most `wallpaper::MOST_LIQUID_PIXELS` pixels large), held under the limit of its strength, and written as
/// PNG, because JPEG can put a pixel back over the limit. Frosted glass is written by Windows as it always was; liquid glass, which is cut
/// from a larger copy, is written by `png_of`.
fn picture(held: &Held, rect: PxRect, pane: Pane, surface: Surface) -> Cut {
    let copy = held.of(pane.material);
    let mut image = copy.strip(rect, pane.material);
    if let Some(make) = glass_steps::make(pane, surface) {
        glass_steps::hold_under(&mut image, &make, copy.around(rect));
    }
    match pane.material {
        Material::Frosted => imaging::encode(&image, false, Format::Png).ok(),
        Material::Liquid => png_of(&image),
    }
}

/// The table of the checksum that every chunk of a PNG ends with (CRC-32, as the standard has it).
const CRC_TABLE: [u32; 256] = {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut crc = n as u32;
        let mut bit = 0;
        while bit < 8 {
            crc = if crc & 1 == 1 { 0xedb8_8320 ^ (crc >> 1) } else { crc >> 1 };
            bit += 1;
        }
        table[n] = crc;
        n += 1;
    }
    table
};

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = !0u32;
    for byte in parts.iter().flat_map(|part| part.iter()) {
        crc = CRC_TABLE[usize::from((crc as u8) ^ byte)] ^ (crc >> 8);
    }
    !crc
}

/// The checksum that the end of a zlib stream has.
fn adler32(bytes: &[u8]) -> u32 {
    let (mut a, mut b) = (1u32, 0u32);
    // Long enough runs that the sums cannot overflow before they are reduced.
    for run in bytes.chunks(5552) {
        for byte in run {
            a += u32::from(*byte);
            b += a;
        }
        (a, b) = (a % 65521, b % 65521);
    }
    (b << 16) | a
}

/// The most pixels along a side of a picture that `png_of` writes.
const MOST_PNG_SIDE: usize = 1 << 15;

/// A picture as PNG the quick way: 8 bits each of red, green and blue, no filter and no compression (the blocks of the zlib stream are
/// stored). Windows' encoder takes some 3 ms for what a panel shows and this a fraction of one; the file is a few hundred kilobytes where
/// Windows' is fifty, and it goes no further than the page of this program, over memory. The alpha is not written: what is cut is opaque.
/// None for a picture that is empty or whose pixels are not as many as its size says.
fn png_of(image: &imaging::Image) -> Option<Vec<u8>> {
    const BLOCK: usize = 65535;
    let (width, height) = (image.width as usize, image.height as usize);
    if width == 0 || height == 0 || width > MOST_PNG_SIDE || height > MOST_PNG_SIDE || image.bgra.len() != width * height * 4 {
        return None;
    }
    // The lines as a PNG has them: a byte that says how the line is filtered (not at all), and red, green and blue of each pixel.
    let mut lines = vec![0u8; (1 + width * 3) * height];
    for (line, row) in lines.chunks_exact_mut(1 + width * 3).zip(image.bgra.chunks_exact(width * 4)) {
        for (to, from) in line[1..].chunks_exact_mut(3).zip(row.chunks_exact(4)) {
            to.copy_from_slice(&[from[2], from[1], from[0]]);
        }
    }
    let blocks = lines.len().div_ceil(BLOCK);
    let mut data = Vec::with_capacity(2 + lines.len() + blocks * 5 + 4);
    data.extend([0x78, 0x01]);
    for (at, block) in lines.chunks(BLOCK).enumerate() {
        let length = block.len() as u16;
        data.push(u8::from(at + 1 == blocks));
        data.extend(length.to_le_bytes());
        data.extend((!length).to_le_bytes());
        data.extend(block);
    }
    data.extend(adler32(&lines).to_be_bytes());
    let mut png = Vec::with_capacity(data.len() + 57);
    png.extend(b"\x89PNG\r\n\x1a\n");
    let mut chunk = |kind: &[u8; 4], body: &[u8]| {
        png.extend((body.len() as u32).to_be_bytes());
        png.extend(kind);
        png.extend(body);
        png.extend(crc32(&[kind, body]).to_be_bytes());
    };
    let size = |side: usize| (side as u32).to_be_bytes();
    chunk(b"IHDR", &[size(width).as_slice(), size(height).as_slice(), &[8, 2, 0, 0, 0]].concat());
    chunk(b"IDAT", &data);
    chunk(b"IEND", &[]);
    Some(png)
}

/// Cuts the strips from the copies and encodes them: no lock is held while it runs. A strip that is solid is not cut, and its text
/// follows the theme, which is the colour of the flat glass that it is drawn with. The text that the pictures judge is judged on the
/// blurred copy whatever the kind of glass.
fn cut(views: &[View], copies: &Copies, strips: &Strips, was: &Schemes, panes: &Panes) -> Cuts {
    // The copies under the view of this number, and the rectangle as it lies on that display.
    let under = |on: usize, rect: PxRect| {
        let view = views.get(on)?;
        Some((copy_of(copies, &view.source)?, rect.offset(-view.display.left, -view.display.top)))
    };
    let judged = schemes(|on, rect| under(on, rect).map_or(0.0, |(held, rect)| held.blurred.brightness(rect)), strips, was);
    let schemes = Schemes {
        bars: if panes.bar == GlassStep::Solid { vec![panes.theme; judged.bars.len()] } else { judged.bars },
        dock: if panes.dock == GlassStep::Solid { panes.theme } else { judged.dock },
    };
    let encoded = |pane: Pane, surface: Surface, on: usize, rect: PxRect| {
        if pane.step == GlassStep::Solid {
            return None;
        }
        under(on, rect).and_then(|(held, rect)| picture(held, rect, pane, surface))
    };
    Cuts {
        bars: strips.bars.iter().zip(&schemes.bars).enumerate().map(|(on, (bar, judged))| encoded(panes.bar(*judged), Surface::Bar, on, *bar)).collect(),
        dock: encoded(panes.dock(schemes.dock), Surface::Shelf, strips.dock_on, strips.dock),
        schemes,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::screens::pretend;
    use wowos_shell::displays::Display;
    use wowos_shell::model::{DockDisplay, DockPosition, GridDarkness, Settings, StripGlass, TextColour};

    /// The panes of the program as it comes: transparent Windows in the theme given, everything standard, liquid.
    fn usual(theme: Scheme) -> Panes {
        Panes::of(&Settings::default(), theme, true)
    }

    /// The panes when every surface is solid, as Windows with less transparency has them.
    fn flat(theme: Scheme) -> Panes {
        Panes::of(&Settings::default(), theme, false)
    }

    #[test]
    fn text_colour_follows_the_wallpaper_without_flickering() {
        assert_eq!(scheme_for(0.30, Scheme::Dark), Scheme::Dark);
        assert_eq!(scheme_for(0.70, Scheme::Dark), Scheme::Light);
        // In the gap between the two thresholds, whatever was chosen stays.
        assert_eq!(scheme_for(0.58, Scheme::Dark), Scheme::Dark);
        assert_eq!(scheme_for(0.58, Scheme::Light), Scheme::Light);
        assert_eq!(scheme_for(0.40, Scheme::Light), Scheme::Dark);
    }

    // The shelf ---------------------------------------------------------------------------------

    #[test]
    fn the_shelf_is_the_middle_half_of_the_strip_the_dock_keeps() {
        assert_eq!(shelf_zone(PxRect::new(0, 1125, 1920, 1200)), PxRect::new(480, 1125, 1440, 1200));
        // The same on a display that does not start at the origin, and with a width that does not divide.
        assert_eq!(shelf_zone(PxRect::new(-1920, 1000, 0, 1066)), PxRect::new(-1440, 1000, -480, 1066));
        assert_eq!(shelf_zone(PxRect::new(0, 10, 1001, 20)), PxRect::new(250, 10, 751, 20));
        // Nothing to measure is still a rectangle, and never a panic.
        assert_eq!(shelf_zone(PxRect::new(5, 5, 5, 5)), PxRect::new(5, 5, 5, 5));
        assert_eq!(shelf_zone(PxRect::new(0, 0, 9, 3)), PxRect::new(2, 0, 7, 3));
        // A strip that stands upright is that of a dock at the side.
        assert_eq!(shelf_zone(PxRect::new(1826, 35, 1920, 1200)), PxRect::new(1826, 326, 1920, 909));
    }

    /// The bar and the dock on one display, and with a second one next to it, at another scale and higher.
    const ONE: [(i32, i32, f64); 1] = [(1920, 1200, 1.25)];
    const TWO: [(i32, i32, f64); 2] = [(1920, 1200, 1.25), (2560, 1440, 1.0)];

    fn screens(displays: Vec<Display>, settings: &Settings, home: Option<&str>) -> Screens {
        Screens::new(displays, settings, home, |display| display.bounds)
    }

    #[test]
    fn the_dock_is_judged_on_its_shelf_and_each_bar_on_itself() {
        let measured = Mutex::new(Vec::new());
        let strips = Strips::of(&screens(pretend(&TWO), &Settings::default(), None)).unwrap();
        let was = Schemes { bars: vec![Scheme::Dark], dock: Scheme::Light };
        let result = schemes(
            |on, rect| {
                lock(&measured).push((on, rect));
                // Light under the first bar and the shelf, and in between under the second bar.
                if rect == strips.bars[1] { 0.58 } else { 0.9 }
            },
            &strips,
            &was,
        );
        assert_eq!(*lock(&measured), [(0, strips.bars[0]), (1, strips.bars[1]), (0, strips.shelf)], "no other part of the dock window is measured");
        assert_eq!(result, Schemes { bars: vec![Scheme::Light, Scheme::Dark], dock: Scheme::Light }, "a new bar begins with light text");
    }

    #[test]
    fn the_shelf_zone_comes_from_the_strip_the_dock_reserves() {
        let screens = screens(pretend(&ONE), &Settings::default(), None);
        let strips = Strips::of(&screens).unwrap();
        assert_eq!(strips.shelf, shelf_zone(screens.with_dock().unwrap().layout.dock_reserved));
        assert!(strips.shelf.height() < strips.dock.height(), "less than the whole dock window");
        assert_eq!((strips.shelf.bottom, strips.dock_on), (1200, 0));
    }

    #[test]
    fn the_strip_of_the_dock_is_cut_on_the_display_the_dock_is_on() {
        let mut settings = Settings::default();
        settings.dock.display = DockDisplay::Pointer;
        let strips = Strips::of(&screens(pretend(&TWO), &settings, Some("D2"))).unwrap();
        assert_eq!((strips.dock_on, strips.dock.left, strips.dock.right), (1, 1920, 4480));
        assert!(Strips::of(&Screens::default()).is_none(), "no display, no strip");
    }

    // Which change needs which work -----------------------------------------------------------------

    fn picture(name: &str) -> SourceKey {
        SourceKey {
            picture: Some(name.into()),
            modified: Some(SystemTime::UNIX_EPOCH),
            arrangement: "Fill(0, 0, 0)".into(),
            size: (1920, 1200),
            part: None,
        }
    }

    fn strips_for(settings: &Settings) -> Strips {
        Strips::of(&screens(pretend(&ONE), settings, None)).unwrap()
    }

    fn frosted(source: &SourceKey, strips: &Strips) -> Look {
        frosted_as(source, strips, &usual(Scheme::Dark))
    }

    fn frosted_as(source: &SourceKey, strips: &Strips, panes: &Panes) -> Look {
        let views = vec![View { display: PxRect::new(0, 0, 1920, 1200), source: source.clone() }];
        Look::Pictures { views, strips: strips.clone(), tints: Tints::of(panes) }
    }

    /// The plan when the copies made from `held` are there.
    fn plan_with(published: Option<&Look>, held: &[&SourceKey], wanted: &Look) -> Work {
        plan(published, |key, _| held.contains(&key), wanted)
    }

    #[test]
    fn nothing_made_yet_needs_everything() {
        assert_eq!(plan_with(None, &[], &frosted(&picture("a"), &strips_for(&Settings::default()))), Work::Everything);
    }

    #[test]
    fn the_same_keys_need_nothing() {
        let source = picture("a");
        let look = frosted(&source, &strips_for(&Settings::default()));
        assert_eq!(plan_with(Some(&look), &[&source], &look), Work::Nothing);
    }

    #[test]
    fn a_change_of_the_bar_height_or_the_dock_size_only_cuts_the_strips_again() {
        let source = picture("a");
        let base = Settings::default();
        let held = strips_for(&base);
        let mut taller = base.clone();
        taller.bar.height = base.bar.height + 6;
        let mut bigger = base.clone();
        bigger.dock.size = base.dock.size + 20;
        let mut magnified = base.clone();
        magnified.dock.magnify_scale = 2.1;
        for settings in [taller, bigger, magnified] {
            let wanted = strips_for(&settings);
            assert_ne!(wanted, held, "the change moves a strip");
            assert_eq!(plan_with(Some(&frosted(&source, &held)), &[&source], &frosted(&source, &wanted)), Work::Strips);
        }
    }

    #[test]
    fn a_change_of_what_the_copy_is_made_from_needs_everything() {
        let source = picture("a");
        let strips = strips_for(&Settings::default());
        let held = frosted(&source, &strips);
        let other_file = picture("b");
        let mut newer = source.clone();
        newer.modified = Some(SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(5));
        let mut placed = source.clone();
        placed.arrangement = "Fit(0, 0, 0)".into();
        let mut colour = source.clone();
        colour.arrangement = "Fill(9, 9, 9)".into();
        let mut display = source.clone();
        display.size = (2560, 1440);
        let mut no_picture = source.clone();
        no_picture.picture = None;
        for wanted in [other_file, newer, placed, colour, display, no_picture] {
            assert_eq!(plan_with(Some(&held), &[&source], &frosted(&wanted, &strips)), Work::Everything, "{wanted:?}");
        }
    }

    #[test]
    fn both_changing_at_once_needs_everything() {
        let source = picture("a");
        let mut settings = Settings::default();
        let held = frosted(&source, &strips_for(&settings));
        settings.dock.size = 80;
        assert_eq!(plan_with(Some(&held), &[&source], &frosted(&picture("b"), &strips_for(&settings))), Work::Everything);
    }

    #[test]
    fn a_strips_plan_never_trusts_a_copy_that_is_not_held() {
        // Published as frosted, but no copy to cut from (or one made from another picture).
        let source = picture("a");
        let look = frosted(&source, &strips_for(&Settings::default()));
        assert_eq!(plan_with(Some(&look), &[], &look), Work::Everything);
        assert_eq!(plan_with(Some(&look), &[&picture("b")], &look), Work::Everything);
    }

    #[test]
    fn plain_glass_follows_the_theme_and_the_number_of_bars_and_nothing_else() {
        let plain = |theme, bars| Look::Plain(Tints::of(&flat(theme)), bars);
        let wanted = plain(Scheme::Dark, 1);
        assert_eq!(plan_with(None, &[], &wanted), Work::Plain);
        assert_eq!(plan_with(Some(&plain(Scheme::Dark, 1)), &[], &wanted), Work::Nothing);
        assert_eq!(plan_with(Some(&plain(Scheme::Light, 1)), &[], &wanted), Work::Plain);
        assert_eq!(plan_with(Some(&plain(Scheme::Dark, 2)), &[], &wanted), Work::Plain);
        // From frosted to plain, whatever copy is held.
        let source = picture("a");
        assert_eq!(plan_with(Some(&frosted(&source, &strips_for(&Settings::default()))), &[&source], &wanted), Work::Plain);
    }

    #[test]
    fn going_from_plain_back_to_frosted_needs_everything() {
        // The copy is let go while the glass is plain.
        let wanted = frosted(&picture("a"), &strips_for(&Settings::default()));
        assert_eq!(plan_with(Some(&Look::Plain(Tints::of(&flat(Scheme::Dark)), 1)), &[], &wanted), Work::Everything);
    }

    #[test]
    fn a_glass_that_has_made_nothing_has_nothing_to_give() {
        let glass = Glass::default();
        assert_eq!(glass.work_done(), (0, 0));
        assert!(glass.image("bar", None).is_none());
        // No copy of the wallpaper yet, so no backdrop can be cut from it (and no COM is needed to say so).
        assert!(lock(&glass.inner).copies.is_empty());
    }

    // Several displays -------------------------------------------------------------------------------

    fn wall(path: Option<&str>, position: Position) -> Wallpaper {
        Wallpaper { path: path.map(str::to_owned), position, background: (0, 0, 0) }
    }

    fn key(wall: &Wallpaper, display: PxRect, desktop: PxRect) -> SourceKey {
        source_key(wall, display, desktop, |_| None)
    }

    #[test]
    fn displays_of_one_size_with_one_picture_share_a_copy() {
        let (left, right) = (PxRect::new(0, 0, 1920, 1080), PxRect::new(1920, 0, 3840, 1080));
        let desktop = PxRect::new(0, 0, 3840, 1080);
        let filled = wall(Some("a"), Position::Fill);
        assert_eq!(key(&filled, left, desktop), key(&filled, right, desktop));
        // Another picture, another size, or one picture over both of them.
        assert_ne!(key(&filled, left, desktop), key(&wall(Some("b"), Position::Fill), right, desktop));
        assert_ne!(key(&filled, left, desktop), key(&filled, PxRect::new(1920, 0, 4480, 1440), desktop));
        let spread = wall(Some("a"), Position::Span);
        assert_ne!(key(&spread, left, desktop), key(&spread, right, desktop));
        assert_eq!(key(&spread, right, desktop).part, Some((right, desktop)));
        // On its own a display shows the same as with the picture filled, so nothing has to be made again when it is moved.
        assert_eq!(key(&spread, left, left).part, None);
    }

    /// A pass of `refresh` on plain-colour wallpapers (one for each display), whose pictures are made for real and for which Windows
    /// is asked to encode, so the calling thread needs COM.
    fn made_by(glass: &Glass, screens: &Screens, colours: [(u8, u8, u8); 2], panes: &Panes) -> model::Glass {
        let walls: Vec<Wallpaper> = colours.map(|background| Wallpaper { path: None, position: Position::Fill, background }).into();
        let views = views(&screens.bounds(), &walls);
        let strips = Strips::of(screens).unwrap();
        let held = lock(&glass.inner).copies.clone();
        let was = lock(&glass.inner).schemes.clone();
        let copies = glass.copies_for(&views, &walls, &held, panes.material == Material::Liquid, Instant::now());
        let cuts = cut(&views, &copies, &strips, &was, panes);
        glass.put_away(Made { views, strips, tints: Tints::of(panes), copies, cuts }, panes)
    }

    #[test]
    fn the_glass_of_two_displays_is_made_once_for_each_picture_and_goes_with_them() {
        // Plain colours: no picture is read, and no COM is needed for that, but encoding needs it.
        let _com = wowos_shell::com::ComGuard::apartment();
        let glass = Glass::default();
        let both = screens(pretend(&[(1920, 1200, 1.25), (1920, 1200, 1.0)]), &Settings::default(), None);
        let panes = usual(Scheme::Dark);
        let look = |glass: &Glass, screens: &Screens, colours| made_by(glass, screens, colours, &panes);
        let made = look(&glass, &both, [(0, 0, 0), (0, 0, 0)]);
        assert_eq!(glass.work_done().0, 1, "the same for both");
        assert_eq!(made.bars.iter().map(|bar| bar.image.clone().unwrap()).collect::<Vec<_>>(), ["http://glass.localhost/bar?rev=1", "http://glass.localhost/bar-2?rev=1"]);
        assert!(["bar", "bar-2", "dock"].iter().all(|name| glass.image(name, None).is_some()));
        // The second display becomes white: only its copy is made, and only its bar changes its text.
        let made = look(&glass, &both, [(0, 0, 0), (255, 255, 255)]);
        assert_eq!(glass.work_done().0, 2);
        assert_eq!(made.bars.iter().map(|bar| bar.scheme).collect::<Vec<_>>(), [Scheme::Dark, Scheme::Light]);
        assert_eq!(made.dock.scheme, Scheme::Dark, "it is on the first display");
        // What opens on a display lies on the copy of that one.
        let second = both.all()[1].display.bounds;
        let pane = panes.rest();
        assert_eq!(glass.backdrop("panel", second, PxRect::from_size(2000, 100, 300, 200), pane).as_deref(), Some("http://glass.localhost/panel?rev=1"));
        // It goes: its bar's picture and its copy with it. The panel's stays.
        let one = screens(pretend(&[(1920, 1200, 1.25)]), &Settings::default(), None);
        let made = look(&glass, &one, [(0, 0, 0), (0, 0, 0)]);
        assert_eq!((made.bars.len(), glass.work_done().0), (1, 2));
        assert!(glass.image("bar-2", None).is_none() && glass.image("bar", None).is_some() && glass.image("panel", None).is_some());
        assert_eq!(lock(&glass.inner).copies.len(), 1);
    }

    #[test]
    fn plain_glass_is_made_for_every_bar() {
        let glass = Glass::default();
        let both = screens(pretend(&TWO), &Settings::default(), None);
        let panes = flat(Scheme::Light);
        let made = glass.refresh(&both, &panes, false).unwrap();
        assert_eq!(made.bars.iter().map(|bar| (bar.scheme, bar.image.is_some())).collect::<Vec<_>>(), [(Scheme::Light, false); 2]);
        assert!(glass.refresh(&both, &panes, false).is_none(), "nothing has changed");
        let one = screens(pretend(&ONE), &Settings::default(), None);
        assert_eq!(glass.refresh(&one, &panes, false).map(|made| made.bars.len()), Some(1));
        assert!(glass.backdrop("panel", PxRect::new(0, 0, 1920, 1200), PxRect::new(0, 0, 10, 10), panes.rest()).is_none());
    }

    #[test]
    fn plain_glass_says_what_it_is_in_its_strips() {
        let glass = Glass::default();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let mut settings = Settings::default();
        settings.appearance.material = Material::Frosted;
        let made = glass.refresh(&one, &Panes::of(&settings, Scheme::Light, false), false).unwrap();
        let flat = Pane { scheme: Scheme::Light, material: Material::Frosted, step: GlassStep::Solid };
        assert_eq!((made.bars[0].pane(), made.dock.pane()), (flat, flat));
        // The person chose light text: it sits on dark glass, though Windows has the light theme.
        settings.appearance.text = TextColour::Light;
        let made = glass.refresh(&one, &Panes::of(&settings, Scheme::Light, false), false).unwrap();
        assert_eq!((made.bars[0].scheme, made.dock.scheme), (Scheme::Dark, Scheme::Dark));
    }

    #[test]
    fn a_change_of_kind_or_strength_or_text_publishes_the_strips_again_and_cuts_no_copy_again() {
        let source = picture("a");
        let strips = strips_for(&Settings::default());
        let held = frosted(&source, &strips);
        let mut settings = Settings::default();
        let changed = |settings: &Settings| frosted_as(&source, &strips, &Panes::of(settings, Scheme::Dark, true));
        assert_eq!(plan_with(Some(&held), &[&source], &changed(&settings)), Work::Nothing);
        settings.appearance.material = Material::Frosted;
        assert_eq!(plan_with(Some(&held), &[&source], &changed(&settings)), Work::Strips, "kind");
        settings = Settings::default();
        settings.bar.glass = StripGlass::Dense;
        assert_eq!(plan_with(Some(&held), &[&source], &changed(&settings)), Work::Strips, "strength of the bar");
        settings = Settings::default();
        settings.appearance.text = TextColour::Dark;
        assert_eq!(plan_with(Some(&held), &[&source], &changed(&settings)), Work::Strips, "text");
        // Another strength of what opens moves no strip.
        settings = Settings::default();
        settings.appearance.glass = GlassStep::Dense;
        settings.bar.glass = StripGlass::Standard;
        settings.dock.glass = StripGlass::Standard;
        assert_eq!(plan_with(Some(&held), &[&source], &changed(&settings)), Work::Nothing, "strength of the rest");
    }

    #[test]
    fn the_theme_moves_the_strips_only_while_one_of_them_is_solid() {
        let source = picture("a");
        let strips = strips_for(&Settings::default());
        let at = |settings: &Settings, theme| frosted_as(&source, &strips, &Panes::of(settings, theme, true));
        let mut settings = Settings::default();
        assert_eq!(plan_with(Some(&at(&settings, Scheme::Dark)), &[&source], &at(&settings, Scheme::Light)), Work::Nothing);
        settings.dock.glass = StripGlass::Solid;
        assert_eq!(plan_with(Some(&at(&settings, Scheme::Dark)), &[&source], &at(&settings, Scheme::Light)), Work::Strips);
    }

    #[test]
    fn a_solid_strip_has_no_picture_and_the_others_keep_theirs() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let glass = Glass::default();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let mut settings = Settings::default();
        let made = made_by(&glass, &one, [(255, 255, 255); 2], &Panes::of(&settings, Scheme::Dark, true));
        assert!(made.bars[0].image.is_some() && made.dock.image.is_some());
        assert_eq!(made.bars[0].scheme, Scheme::Light, "a white wallpaper wants dark text");
        // The bar goes solid: its picture goes, and its text follows the theme, which is what its flat colour follows.
        settings.bar.glass = StripGlass::Solid;
        let made = made_by(&glass, &one, [(255, 255, 255); 2], &Panes::of(&settings, Scheme::Dark, true));
        assert!(made.bars[0].image.is_none() && glass.image("bar", None).is_none());
        assert_eq!(made.bars[0].pane(), Pane { scheme: Scheme::Dark, material: Material::Liquid, step: GlassStep::Solid });
        assert!(made.dock.image.is_some() && glass.image("dock", None).is_some());
        assert_eq!(made.dock.pane(), Pane { scheme: Scheme::Light, material: Material::Liquid, step: GlassStep::Standard });
    }

    #[test]
    fn the_text_the_person_chose_is_the_text_of_the_strips_while_the_pictures_keep_judging() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let glass = Glass::default();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let mut settings = Settings::default();
        settings.appearance.text = TextColour::Light;
        let made = made_by(&glass, &one, [(255, 255, 255); 2], &Panes::of(&settings, Scheme::Light, true));
        assert_eq!((made.bars[0].scheme, made.dock.scheme), (Scheme::Dark, Scheme::Dark), "light text, on a white wallpaper too");
        assert_eq!(lock(&glass.inner).schemes, Schemes { bars: vec![Scheme::Light], dock: Scheme::Light }, "what the picture says is kept");
        // Back to following the picture: the text is what the picture said all along.
        settings.appearance.text = TextColour::Auto;
        let made = made_by(&glass, &one, [(255, 255, 255); 2], &Panes::of(&settings, Scheme::Light, true));
        assert_eq!((made.bars[0].scheme, made.dock.scheme), (Scheme::Light, Scheme::Light));
    }

    #[test]
    fn a_backdrop_is_cut_for_every_pane_but_a_solid_one() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let glass = Glass::default();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let panes = usual(Scheme::Dark);
        made_by(&glass, &one, [(0, 0, 0); 2], &panes);
        let (display, rect) = (PxRect::new(0, 0, 1920, 1200), PxRect::from_size(100, 100, 300, 200));
        for pane in [panes.rest(), Pane { material: Material::Frosted, ..panes.rest() }, Pane { step: GlassStep::Clear, ..panes.rest() }] {
            assert!(glass.backdrop("panel", display, rect, pane).is_some(), "{pane:?}");
        }
        let solid = Pane { step: GlassStep::Solid, ..panes.rest() };
        assert!(glass.backdrop("panel", display, rect, solid).is_none());
    }

    // The kinds of glass, and what each is cut from ---------------------------------------------------------------

    /// A folder of its own for one test: the program's tests run side by side.
    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-glass-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// A wallpaper that is a bright picture with edges in it (squares, light on lighter), a JPEG in a folder of its own, filled over the display.
    fn bright_wall(name: &str, (width, height): (u32, u32)) -> Wallpaper {
        let mut picture = imaging::Image::new(width, height);
        for (at, pixel) in picture.bgra.chunks_exact_mut(4).enumerate() {
            let (x, y) = (at as u32 % width, at as u32 / width);
            let square = ((x / 50 + y / 50) % 2) * 70;
            let (r, g, b) = (110 + square + x * 60 / width, 120 + square + y * 60 / height, 150 + square / 2);
            pixel.copy_from_slice(&[b.min(255) as u8, g.min(255) as u8, r.min(255) as u8, 255]);
        }
        let path = scratch(name).join("wall.jpg");
        std::fs::write(&path, imaging::encode(&picture, false, Format::Jpeg).unwrap()).unwrap();
        Wallpaper { path: Some(path.to_string_lossy().into_owned()), position: Position::Fill, background: (0, 0, 0) }
    }

    fn colour_wall(rgb: (u8, u8, u8)) -> Wallpaper {
        Wallpaper { path: None, position: Position::Fill, background: rgb }
    }

    /// The panes for glass of this kind at the usual strength, in the theme given, with Windows' transparency on.
    fn panes_of(material: Material, theme: Scheme) -> Panes {
        let mut settings = Settings::default();
        settings.appearance.material = material;
        Panes::of(&settings, theme, true)
    }

    fn png_width(png: &[u8]) -> u32 {
        u32::from_be_bytes(png[16..20].try_into().unwrap())
    }

    #[test]
    fn frosted_glass_at_the_usual_strength_is_cut_as_it_always_was() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("old-way", (1600, 1000));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let display = one.bounds()[0];
        // The copy as it has always been made, and what was cut from it and written as PNG, which is all that the old way did.
        let copy = GlassSource::render(&wall, display, display);
        let old = |rect: PxRect| imaging::encode(&copy.strip(rect, Material::Frosted), false, Format::Png).unwrap();
        let strips = Strips::of(&one).unwrap();
        let rect = PxRect::from_size(300, 200, 500, 700);
        for theme in [Scheme::Dark, Scheme::Light] {
            let (glass, panes) = (Glass::default(), panes_of(Material::Frosted, theme));
            glass.refresh_from(&one, &panes, false, |_| vec![wall.clone()]).unwrap();
            assert_eq!(*glass.image("bar", None).unwrap(), old(strips.bars[0]), "{theme:?}");
            assert_eq!(*glass.image("dock", None).unwrap(), old(strips.dock), "{theme:?}");
            glass.backdrop("panel", display, rect, panes.rest()).unwrap();
            assert_eq!(*glass.image("panel", None).unwrap(), old(rect), "{theme:?}");
            assert!(lock(&glass.inner).copies[0].1.clear.is_none(), "frosted glass holds no clear copy");
        }
    }

    #[test]
    fn liquid_glass_is_cut_from_the_clear_copy_and_held_under_the_limit_of_its_strength() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("liquid", (1600, 1000));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let display = one.bounds()[0];
        let (soft, clear) = GlassSource::render_both(&wall, display, display);
        let rect = PxRect::from_size(300, 200, 500, 700);
        let strips = Strips::of(&one).unwrap();
        for theme in [Scheme::Dark, Scheme::Light] {
            let mut settings = Settings::default();
            settings.appearance.glass = GlassStep::Clear;
            let panes = Panes::of(&settings, theme, true);
            let glass = Glass::default();
            glass.refresh_from(&one, &panes, false, |_| vec![wall.clone()]).unwrap();
            // What the code is to make: the copy of the kind, cut, held under the limit of the pane and surface, as PNG.
            let written = |pane: Pane, image: &imaging::Image| match pane.material {
                Material::Liquid => png_of(image).unwrap(),
                Material::Frosted => imaging::encode(image, false, Format::Png).unwrap(),
            };
            let expected = |copy: &GlassSource, rect: PxRect, pane: Pane, surface: Surface| {
                let mut image = copy.strip(rect, pane.material);
                let before = written(pane, &image);
                glass_steps::hold_under(&mut image, &glass_steps::make(pane, surface).unwrap(), copy.around(rect));
                (written(pane, &image), before)
            };
            let pane = panes.rest();
            let (held, unheld) = expected(&clear, rect, pane, Surface::Panel);
            glass.backdrop("panel", display, rect, pane).unwrap();
            assert_eq!(*glass.image("panel", None).unwrap(), held, "{theme:?}: a panel of liquid glass");
            assert_ne!(held, unheld, "{theme:?}: this wallpaper has something above the limit, or the test proves nothing");
            // Frosted glass at a step that has a limit is held too, on the soft copy.
            let frosted = Pane { material: Material::Frosted, ..pane };
            glass.backdrop("menu", display, rect, frosted).unwrap();
            assert_eq!(*glass.image("menu", None).unwrap(), expected(&soft, rect, frosted, Surface::Panel).0, "{theme:?}: frosted and clear");
            // The strips: the bar's and the dock's own surfaces, each on the picture that the pane says, and the text the pictures judged.
            let bar = made_pane(&glass, 0);
            assert_eq!(*glass.image("bar", None).unwrap(), expected(&clear, strips.bars[0], bar, Surface::Bar).0, "{theme:?}: the bar");
            assert_eq!(*glass.image("dock", None).unwrap(), expected(&clear, strips.dock, dock_pane(&glass), Surface::Shelf).0, "{theme:?}: the dock");
        }
    }

    /// The pane that the bar of this seat was last published with.
    fn made_pane(glass: &Glass, seat: usize) -> Pane {
        let inner = lock(&glass.inner);
        let Some(Look::Pictures { tints, .. }) = &inner.published else { panic!("nothing is published") };
        let judged = inner.schemes.bars[seat];
        Pane { scheme: tints.text.unwrap_or(judged), material: tints.material, step: tints.bar }
    }

    fn dock_pane(glass: &Glass) -> Pane {
        let inner = lock(&glass.inner);
        let Some(Look::Pictures { tints, .. }) = &inner.published else { panic!("nothing is published") };
        Pane { scheme: tints.text.unwrap_or(inner.schemes.dock), material: tints.material, step: tints.dock }
    }

    #[test]
    fn a_strip_of_liquid_glass_is_not_held_at_a_thousand_pixels() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("long", (1600, 1000));
        let big = screens(pretend(&[(3840, 2160, 1.0)]), &Settings::default(), None);
        let display = big.bounds()[0];
        let (glass, liquid) = (Glass::default(), panes_of(Material::Liquid, Scheme::Dark));
        glass.refresh_from(&big, &liquid, false, |_| vec![wall.clone()]).unwrap();
        // 3000 by 120 is 1500 by 60 of the clear copy, which is more than the limit: shrunk in its shape, to 1000 by 40, and no further.
        let rect = PxRect::from_size(100, 100, 3000, 120);
        glass.backdrop("wide", display, rect, liquid.rest()).unwrap();
        assert_eq!(png_size(&glass.image("wide", None).unwrap()), (1000, 40), "a copy of the glass at half its size, until that is more than the limit");
        // One of 3000 by 40 is 1500 by 20: 30,000 pixels, under the limit, and so half the size of the glass.
        glass.backdrop("wide", display, PxRect::from_size(100, 100, 3000, 40), liquid.rest()).unwrap();
        assert_eq!(png_size(&glass.image("wide", None).unwrap()), (1500, 20));
        glass.backdrop("wide", display, rect, Pane { material: Material::Frosted, ..liquid.rest() }).unwrap();
        assert_eq!(png_width(&glass.image("wide", None).unwrap()), 375, "the soft copy is an eighth of the display, and frosted glass has no limit");
    }

    /// The width and the height of a PNG, from its header.
    fn png_size(png: &[u8]) -> (u32, u32) {
        (png_width(png), u32::from_be_bytes(png[20..24].try_into().unwrap()))
    }

    #[test]
    fn every_picture_of_liquid_glass_has_at_most_forty_thousand_pixels_and_those_of_frosted_glass_are_as_they_were() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("limit", (1600, 1000));
        let most = wallpaper::MOST_LIQUID_PIXELS;
        let three = [(1920, 1200, 1.25), (3840, 2160, 1.5), (2560, 1440, 1.0)];
        // A display of 1920 by 1200 and one of 3840 by 2160, with the dock lying and upright, and then three displays with a bar each.
        let cases: [(&str, &[(i32, i32, f64)], DockPosition); 5] = [
            ("1920 lying", &three[..1], DockPosition::Bottom),
            ("1920 upright", &three[..1], DockPosition::Left),
            ("3840 lying", &three[1..2], DockPosition::Bottom),
            ("3840 upright", &three[1..2], DockPosition::Right),
            ("three displays", &three, DockPosition::Bottom),
        ];
        for (what, sizes, position) in cases {
            let mut settings = Settings::default();
            settings.dock.position = position;
            let on = screens(pretend(sizes), &settings, None);
            let (liquid, frosted) = (panes_of(Material::Liquid, Scheme::Dark), panes_of(Material::Frosted, Scheme::Dark));
            let (glass, old) = (Glass::default(), Glass::default());
            let made = glass.refresh_from(&on, &liquid, false, |displays| vec![wall.clone(); displays.len()]).unwrap();
            old.refresh_from(&on, &frosted, false, |displays| vec![wall.clone(); displays.len()]).unwrap();
            assert_eq!(made.bars.len(), sizes.len(), "{what}: a bar on each display");
            // The strips: every bar, and the dock.
            let strips = Strips::of(&on).unwrap();
            let mut names: Vec<String> = (0..sizes.len()).map(bar_label).collect();
            names.push("dock".to_owned());
            for name in &names {
                let size = png_size(&glass.image(name, None).unwrap());
                assert!(size.0 * size.1 <= most, "{what}: the picture of the {name} has {size:?}");
            }
            // What opens, at its size on the first display: a menu, the hub, Search, Quick Preview at 60 and at 90 percent of the display.
            let display = on.bounds()[0];
            let scale = on.all()[0].display.scale;
            let css = |w: f64, h: f64| PxRect::from_size(40, 36, (w * scale) as i32, (h * scale) as i32);
            let share = |part: i32| PxRect::from_size(10, 10, display.width() * part / 100, display.height() * part / 100);
            let opens = [
                ("a menu", css(260.0, 320.0)),
                ("the hub", css(404.0, 508.0)),
                ("Search", css(736.0, 576.0)),
                ("Quick Preview 60", share(60)),
                ("Quick Preview 90", share(90)),
                ("the whole display", PxRect::from_size(0, 0, display.width(), display.height())),
            ];
            let mut frosted_over = false;
            for (name, rect) in opens {
                glass.backdrop("panel", display, rect, liquid.rest()).unwrap();
                let size = png_size(&glass.image("panel", None).unwrap());
                assert!(size.0 * size.1 <= most, "{what}: {name} has {size:?}");
                // Half of the glass, as the copy is, where that is no more than the limit.
                let half = ((rect.width() as u32).div_ceil(2), (rect.height() as u32).div_ceil(2));
                if half.0 * half.1 <= most {
                    assert_eq!(size, half, "{what}: {name} is small enough to stay at half the size of the glass");
                } else {
                    assert!(size.0 * size.1 > most * 9 / 10, "{what}: {name} is shrunk no more than it has to be: {size:?}");
                }
                old.backdrop("panel", display, rect, frosted.rest()).unwrap();
                let soft = png_size(&old.image("panel", None).unwrap());
                frosted_over |= soft.0 * soft.1 > most;
                assert_eq!(soft.0, (rect.width() as u32).div_ceil(8).clamp(1, 1024), "{what}: {name}: frosted glass is cut as it always was");
            }
            assert!(frosted_over || sizes[0].0 < 3000, "{what}: at 4K the frosted pictures of a large panel have more than the limit, and are left so");
            // Every strip of the old way is the size it was, and the dock's strip is the dock window's.
            assert_eq!(png_width(&old.image("dock", None).unwrap()), (strips.dock.width() as u32).div_ceil(8), "{what}");
        }
    }

    #[test]
    fn a_change_of_kind_cuts_again_and_reads_the_wallpaper_only_for_a_copy_that_is_missing() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("kinds", (1600, 1000));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let glass = Glass::default();
        let look = |panes: &Panes| glass.refresh_from(&one, panes, false, |_| vec![wall.clone()]);
        let clear = |glass: &Glass| lock(&glass.inner).copies.iter().filter(|(_, held)| held.clear.is_some()).count();
        let (frosted, liquid) = (panes_of(Material::Frosted, Scheme::Dark), panes_of(Material::Liquid, Scheme::Dark));
        assert!(look(&frosted).is_some());
        assert_eq!((glass.work_done(), clear(&glass)), ((1, 1), 0), "frosted: one reading for the soft copy, and no clear one");
        assert!(look(&liquid).is_some());
        assert_eq!((glass.work_done(), clear(&glass)), ((2, 2), 1), "liquid: the clear copy is read for, once");
        assert!(look(&frosted).is_some());
        assert_eq!((glass.work_done(), clear(&glass)), ((2, 3), 0), "frosted again: cut again, nothing read, the clear copy let go");
        assert!(look(&frosted).is_none(), "nothing has changed");
        assert!(look(&liquid).is_some());
        assert_eq!((glass.work_done(), clear(&glass)), ((3, 4), 1));
        // A change of strength or of the text only cuts again.
        let mut settings = Settings::default();
        settings.appearance.glass = GlassStep::Dense;
        assert!(look(&Panes::of(&settings, Scheme::Dark, true)).is_some());
        settings.appearance.text = TextColour::Dark;
        assert!(look(&Panes::of(&settings, Scheme::Dark, true)).is_some());
        assert_eq!((glass.work_done(), clear(&glass)), ((3, 6), 1), "two more cuts, nothing read");
    }

    // Copies made away from the look thread --------------------------------------------------------------------------

    /// A waker that counts how often it was called.
    fn counting() -> (Waker, Arc<AtomicU64>) {
        let calls = Arc::new(AtomicU64::new(0));
        let counted = calls.clone();
        (Arc::new(move || _ = counted.fetch_add(1, Ordering::SeqCst)), calls)
    }

    /// Waits until `done` is so; the thread that makes the copies answers when it is ready, and no test waits for a time that it guesses.
    fn eventually(what: &str, done: impl Fn() -> bool) {
        let started = Instant::now();
        while !done() {
            assert!(started.elapsed() < Duration::from_secs(60), "{what} did not come");
            thread::sleep(Duration::from_millis(5));
        }
    }

    impl Glass {
        /// `refresh_apart` at the time `now`, with the wallpapers that a test gives and a waker of its own.
        fn look_apart(&self, screens: &Screens, panes: &Panes, wake: &Waker, now: Instant, read: impl FnOnce(&[PxRect]) -> Vec<Wallpaper>) -> Option<model::Glass> {
            self.waker.get_or_init(|| wake.clone());
            self.refresh_at(screens, panes, false, now, read, true)
        }

        fn unread_copies(&self) -> Vec<Option<u32>> {
            lock(&self.inner).copies.iter().map(|(_, held)| held.unread.map(|unread| unread.tries)).collect()
        }
    }

    #[test]
    fn a_new_wallpaper_is_made_on_a_thread_of_its_own_and_the_glass_that_is_up_stays_until_it_is_ready() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let (old, new) = (bright_wall("apart-old", (1600, 1000)), colour_wall((200, 40, 40)));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let panes = panes_of(Material::Liquid, Scheme::Dark);
        let (wake, woken) = counting();
        let glass = Glass::default();
        let now = Instant::now();
        assert!(glass.look_apart(&one, &panes, &wake, now, |_| vec![old.clone()]).is_some(), "the first glass of a run is made where it is asked for");
        assert_eq!(woken.load(Ordering::SeqCst), 0, "and no thread was called back");
        let (bar, dock, work) = (glass.image("bar", None).unwrap(), glass.image("dock", None).unwrap(), glass.work_done());
        // The wallpaper changes: nothing is decoded on this thread, nothing is published, and what is up is still the old wallpaper's glass.
        assert!(glass.look_apart(&one, &panes, &wake, now, |_| vec![new.clone()]).is_none());
        assert_eq!(glass.work_done(), work, "nothing was decoded here");
        assert_eq!((glass.image("bar", None).unwrap(), glass.image("dock", None).unwrap()), (bar.clone(), dock.clone()), "no moment of glass that is not the old one's");
        eventually("the copies", || woken.load(Ordering::SeqCst) > 0);
        assert_eq!(woken.load(Ordering::SeqCst), 1, "the look thread is called back once");
        // Cut and published at the next look, from copies that are the ones that are made where they are asked for.
        assert!(glass.look_apart(&one, &panes, &wake, now, |_| vec![new.clone()]).is_some());
        let reference = Glass::default();
        reference.refresh_from(&one, &panes, false, |_| vec![new.clone()]).unwrap();
        for name in ["bar", "dock"] {
            assert_eq!(*glass.image(name, None).unwrap(), *reference.image(name, None).unwrap(), "{name}: the glass of the new wallpaper, byte for byte");
        }
        assert_ne!(*glass.image("bar", None).unwrap(), *bar);
        assert_eq!(glass.work_done().0, work.0 + 1, "decoded once, on the other thread, and counted when it was taken up");
        assert!(!glass.apart.making.load(Ordering::SeqCst));
        assert!(glass.look_apart(&one, &panes, &wake, now, |_| vec![new.clone()]).is_none(), "and nothing more is to be done");
        // While a thread is at it another is not started, and nothing is published.
        glass.apart.making.store(true, Ordering::SeqCst);
        assert!(glass.look_apart(&one, &panes, &wake, now, |_| vec![old.clone()]).is_none());
        assert!(lock(&glass.apart.ready).is_none());
        assert_eq!(woken.load(Ordering::SeqCst), 1);
    }

    #[test]
    fn the_clear_copy_that_liquid_glass_newly_needs_is_made_apart_and_a_change_of_strength_is_not() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("apart-kind", (1600, 1000));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let (frosted, liquid) = (panes_of(Material::Frosted, Scheme::Dark), panes_of(Material::Liquid, Scheme::Dark));
        let (wake, woken) = counting();
        let glass = Glass::default();
        let now = Instant::now();
        let look = |panes: &Panes| glass.look_apart(&one, panes, &wake, now, |_| vec![wall.clone()]);
        assert!(look(&frosted).is_some());
        let soft = glass.image("bar", None).unwrap();
        assert!(look(&liquid).is_none(), "the clear copy is made apart");
        assert_eq!(*glass.image("bar", None).unwrap(), *soft, "the glass that is up is the frosted glass until the liquid glass can be cut from its own copy");
        eventually("the clear copy", || woken.load(Ordering::SeqCst) == 1);
        assert!(look(&liquid).is_some());
        assert_ne!(*glass.image("bar", None).unwrap(), *soft);
        assert_eq!(glass.work_done(), (2, 2), "the clear copy was decoded for once, and the strips cut once for each kind");
        // A change of strength only cuts again, here and at once; so does going back to frosted, which lets the clear copy go.
        let mut settings = Settings::default();
        settings.appearance.glass = GlassStep::Dense;
        assert!(look(&Panes::of(&settings, Scheme::Dark, true)).is_some());
        assert!(look(&frosted).is_some());
        assert_eq!((woken.load(Ordering::SeqCst), glass.work_done().0), (1, 2), "no thread, nothing decoded");
    }

    #[test]
    fn a_picture_that_could_not_be_read_is_read_again_apart_and_the_glass_changes_when_it_can_be() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let dir = scratch("apart-unread");
        let path = dir.join("wall.jpg");
        std::fs::write(&path, b"not a picture").unwrap();
        let modified = std::fs::metadata(&path).unwrap().modified().unwrap();
        let wall = Wallpaper { path: Some(path.to_string_lossy().into_owned()), position: Position::Fill, background: (20, 30, 40) };
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let panes = panes_of(Material::Frosted, Scheme::Dark);
        let (wake, woken) = counting();
        let glass = Glass::default();
        let t0 = Instant::now();
        assert!(glass.look_apart(&one, &panes, &wake, t0, |_| vec![wall.clone()]).is_some());
        assert_eq!(glass.unread_copies(), [Some(1)], "only the colour of the desktop");
        let colour = glass.image("bar", None).unwrap();
        // Not before its time.
        assert!(glass.look_apart(&one, &panes, &wake, t0 + Duration::from_secs(5), |_| vec![wall.clone()]).is_none());
        assert_eq!(woken.load(Ordering::SeqCst), 0);
        // Its time has come and it still cannot be read: tried apart, the colour is the same, so nothing is cut or published again.
        let t1 = t0 + Duration::from_secs(11);
        assert!(glass.look_apart(&one, &panes, &wake, t1, |_| vec![wall.clone()]).is_none());
        eventually("the second try", || woken.load(Ordering::SeqCst) == 1);
        assert!(glass.look_apart(&one, &panes, &wake, t1, |_| vec![wall.clone()]).is_none(), "the same colour: nothing is published again");
        assert_eq!(glass.unread_copies(), [Some(2)], "but the next try is farther off");
        // The picture is good now, with the same name and time: it is read apart, and then the glass is cut from it.
        let good = bright_wall("apart-unread-good", (1600, 1000));
        std::fs::copy(good.path.as_deref().unwrap(), &path).unwrap();
        std::fs::File::options().write(true).open(&path).unwrap().set_modified(modified).unwrap();
        let t2 = t1 + Duration::from_secs(61);
        assert!(glass.look_apart(&one, &panes, &wake, t2, |_| vec![wall.clone()]).is_none());
        eventually("the third try", || woken.load(Ordering::SeqCst) == 2);
        assert!(glass.look_apart(&one, &panes, &wake, t2, |_| vec![wall.clone()]).is_some(), "a picture that can be read is cut at once, though the look is the one that is up");
        assert_eq!(glass.unread_copies(), [None]);
        assert_ne!(*glass.image("bar", None).unwrap(), *colour);
    }

    #[test]
    fn the_copies_are_made_apart_in_the_cases_where_they_are_decoded_and_in_no_other() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let wall = colour_wall((10, 20, 30));
        let display = one.bounds()[0];
        let views = views(&[display], std::slice::from_ref(&wall));
        let now = Instant::now();
        let blurred = || Arc::new(GlassSource::render(&wall, display, display));
        let (soft, both) = (Held::made(blurred(), None, 0, now), Held::made(blurred(), Some(Arc::new(GlassSource::render_clear(&wall, display, display))), 0, now));
        let (later, earlier) = (now + Duration::from_secs(1), now - Duration::from_secs(1));
        let unread = |held: &Held, retry_at: Instant| Held { unread: Some(Unread { tries: 1, retry_at }), ..held.clone() };
        let key = views[0].source.clone();
        let cases: Vec<(&str, Copies)> = vec![
            ("none held", Vec::new()),
            ("only the soft copy", vec![(key.clone(), soft.clone())]),
            ("both copies", vec![(key.clone(), both.clone())]),
            ("a colour that is not to be read again yet", vec![(key.clone(), unread(&both, later))]),
            ("a colour whose time has come", vec![(key.clone(), unread(&both, earlier))]),
            ("a soft colour whose time has come", vec![(key, unread(&soft, earlier))]),
        ];
        for (what, held) in cases {
            for clear in [false, true] {
                let (_, decoded) = make_copies(&views, std::slice::from_ref(&wall), &held, clear, now);
                assert_eq!(needs_render(&held, &views, clear, now), decoded > 0, "{what}, clear copy {clear}: {decoded} decoded");
            }
        }
    }

    #[test]
    fn a_picture_is_asked_for_by_its_number_and_the_one_before_the_newest_is_kept() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("numbers", (1600, 1000));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let glass = Glass::default();
        // Quick changes of kind: each look publishes a strip, and what the page was told is what it can ask for until it is told of the next.
        let mut told: Vec<(u32, Arc<Vec<u8>>)> = Vec::new();
        for round in 0..7 {
            let kind = if round % 2 == 0 { Material::Liquid } else { Material::Frosted };
            let made = glass.refresh_from(&one, &panes_of(kind, Scheme::Dark), false, |_| vec![wall.clone()]).unwrap();
            let strip = &made.bars[0];
            assert!(strip.image.as_deref().unwrap().ends_with(&format!("?rev={}", strip.rev)));
            assert_eq!(strip.material, kind, "the picture and the pane travel in one message");
            told.push((strip.rev, glass.image("bar", Some(strip.rev)).unwrap()));
            for (back, (rev, bytes)) in told.iter().rev().enumerate() {
                let found = glass.image("bar", Some(*rev));
                match back {
                    0 | 1 => assert_eq!(found.as_deref(), Some(&**bytes), "round {round}: number {rev} is the picture that was cut for its pane"),
                    _ => assert!(found.is_none(), "round {round}: number {rev} is too old to be asked for"),
                }
            }
        }
        let [.., (before, was), (newest, now)] = told.as_slice() else { panic!("rounds were made") };
        assert_ne!(was, now, "the pictures of the two kinds are not the same, which is why the number matters");
        // The address as the scheme gets it: a number that is not held, or not a number, has no picture; none at all is the newest.
        assert_eq!(glass.served("/bar", Some(&format!("rev={newest}"))).as_deref(), Some(&**now));
        assert_eq!(glass.served("/bar", Some(&format!("a=1&rev={before}"))).as_deref(), Some(&**was));
        assert_eq!(glass.served("/bar", None).as_deref(), Some(&**now));
        for query in ["rev=0", "rev=999", "rev=", "rev=banana", "rev=-1", "rev=4294967296", "rev=1.5"] {
            assert!(glass.served("/bar", Some(query)).is_none(), "{query}");
        }
        assert!(glass.served("/nothing", None).is_none() && glass.served("/", None).is_none() && glass.served("bar-2", None).is_none());
    }

    #[test]
    fn what_opens_is_asked_for_by_number_too_and_a_panel_that_is_still_shown_keeps_its_picture() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("opens", (1600, 1000));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let display = one.bounds()[0];
        let (glass, liquid) = (Glass::default(), panes_of(Material::Liquid, Scheme::Dark));
        glass.refresh_from(&one, &liquid, false, |_| vec![wall.clone()]).unwrap();
        let rect = PxRect::from_size(300, 200, 500, 700);
        let first = glass.backdrop("panel", display, rect, liquid.rest()).unwrap();
        let first_bytes = glass.served("/panel", first.split_once('?').map(|(_, query)| query)).unwrap();
        // Another panel opens, of the other kind, while the first is still shown: the first is still the first.
        let second = glass.backdrop("panel", display, rect, Pane { material: Material::Frosted, ..liquid.rest() }).unwrap();
        assert_ne!(first, second);
        let query = |address: &str| address.split_once('?').map(|(_, query)| query.to_owned());
        assert_eq!(glass.served("/panel", query(&first).as_deref()).as_deref(), Some(&*first_bytes));
        assert_ne!(glass.served("/panel", query(&second).as_deref()).unwrap(), first_bytes);
        // A third lets the first go, and a page that still asks for it is told there is nothing.
        glass.backdrop("panel", display, rect, liquid.rest()).unwrap();
        assert!(glass.served("/panel", query(&first).as_deref()).is_none());
    }

    #[test]
    fn a_strip_that_goes_solid_leaves_its_last_picture_to_the_page_that_has_not_heard_of_it_yet() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let glass = Glass::default();
        let read = |_: &[PxRect]| vec![colour_wall((200, 150, 100))];
        let mut settings = Settings::default();
        let first = glass.refresh_from(&one, &Panes::of(&settings, Scheme::Dark, true), false, read).unwrap().bars[0].rev;
        settings.bar.glass = StripGlass::Solid;
        let made = glass.refresh_from(&one, &Panes::of(&settings, Scheme::Dark, true), false, read).unwrap();
        assert!(made.bars[0].image.is_none());
        assert!(glass.image("bar", None).is_none(), "no picture is the newest");
        assert!(glass.image("bar", Some(first)).is_some(), "the page that has not been told yet may still ask for the one it has");
        // The dock changes next, and the page has surely heard by now.
        settings.dock.glass = StripGlass::Dense;
        glass.refresh_from(&one, &Panes::of(&settings, Scheme::Dark, true), false, read).unwrap();
        assert!(glass.image("bar", Some(first)).is_none());
    }

    #[test]
    fn a_liquid_backdrop_is_cut_from_the_soft_copy_while_the_clear_one_is_not_made_yet() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("fallback", (1600, 1000));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let display = one.bounds()[0];
        let glass = Glass::default();
        glass.refresh_from(&one, &panes_of(Material::Frosted, Scheme::Dark), false, |_| vec![wall.clone()]).unwrap();
        // The person has just chosen liquid glass and something opens before the look has made the clear copy: it has a picture all the same.
        let pane = Pane { scheme: Scheme::Dark, material: Material::Liquid, step: GlassStep::Clear };
        let rect = PxRect::from_size(300, 200, 500, 700);
        assert!(glass.backdrop("panel", display, rect, pane).is_some());
        let copy = GlassSource::render(&wall, display, display);
        let mut expected = copy.strip(rect, Material::Liquid);
        glass_steps::hold_under(&mut expected, &glass_steps::make(pane, Surface::Panel).unwrap(), copy.around(rect));
        assert_eq!(*glass.image("panel", None).unwrap(), png_of(&expected).unwrap());
    }

    #[test]
    fn the_picture_behind_the_app_grid_is_held_by_its_darkness_and_is_as_it_always_was_at_the_usual_one() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("fallback", (1600, 1000));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let display = one.bounds()[0];
        let glass = Glass::default();
        glass.refresh_from(&one, &panes_of(Material::Frosted, Scheme::Dark), false, |_| vec![wall.clone()]).unwrap();
        // What the App Grid always opens with: dark, frosted, standard.
        let pane = Pane { scheme: Scheme::Dark, material: Material::Frosted, step: GlassStep::Standard };
        let rect = PxRect::new(1, 1, display.right - 1, display.bottom - 1);
        let cut = |surface: Surface| {
            assert!(glass.backdrop_on("grid", display, rect, pane, surface).is_some());
            glass.image("grid", None).unwrap()
        };
        let before = {
            assert!(glass.backdrop("grid", display, rect, pane).is_some());
            glass.image("grid", None).unwrap()
        };
        assert_eq!(cut(Surface::Grid(GridDarkness::Usual)), before, "the usual darkness cuts what was always cut");
        assert_eq!(cut(Surface::Grid(GridDarkness::More)), before, "and so does the darker one");
        let held = cut(Surface::Grid(GridDarkness::Less));
        assert_ne!(held, before, "a bright wallpaper is brought down at the lighter one");
        let (copy, at) = (GlassSource::render(&wall, display, display), rect.offset(-display.left, -display.top));
        let mut expected = copy.strip(at, Material::Frosted);
        glass_steps::hold_under(&mut expected, &glass_steps::make(pane, Surface::Grid(GridDarkness::Less)).unwrap(), copy.around(at));
        assert_eq!(*held, imaging::encode(&expected, false, Format::Png).unwrap());
    }

    #[test]
    fn the_colour_of_the_wallpaper_comes_with_the_copies_and_is_looked_for_alone_where_there_are_none() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let (blue, grey) = (colour_wall((30, 90, 200)), colour_wall((120, 120, 120)));
        // With pictures it is found in the small picture before the blur, and costs no reading of its own.
        let (glass, pictures) = (Glass::default(), usual(Scheme::Dark));
        assert_eq!(glass.wallpaper_accent(), None, "before anything is looked at");
        glass.refresh_from(&one, &pictures, false, |_| vec![blue.clone()]).unwrap();
        assert_eq!((glass.wallpaper_accent().as_deref(), glass.work_done().0), (Some("#1e5ac8"), 1));
        glass.refresh_from(&one, &pictures, false, |_| vec![grey.clone()]).unwrap();
        assert_eq!(glass.wallpaper_accent(), None, "a grey wallpaper has no colour, and what Windows has counts then");
        // Every surface solid: the wallpaper is not read, unless its colour is wanted.
        let (glass, solid) = (Glass::default(), flat(Scheme::Dark));
        glass.refresh_from(&one, &solid, false, |_| panic!("nothing needs the wallpaper")).unwrap();
        assert_eq!((glass.wallpaper_accent(), glass.work_done()), (None, (0, 0)));
        assert!(glass.refresh_from(&one, &solid, true, |_| vec![blue.clone()]).is_none(), "what the pages are told of the glass has not changed");
        assert_eq!((glass.wallpaper_accent().as_deref(), glass.work_done().0), (Some("#1e5ac8"), 1));
        // Looked at again and the same: nothing is drawn again. Another colour, or another picture: it is.
        glass.refresh_from(&one, &solid, true, |_| vec![blue.clone()]);
        assert_eq!(glass.work_done().0, 1);
        glass.refresh_from(&one, &solid, true, |_| vec![colour_wall((200, 40, 40))]);
        assert_eq!((glass.wallpaper_accent().as_deref(), glass.work_done().0), (Some("#c82828"), 2));
        // No longer wanted: it is forgotten, and the wallpaper is not read again.
        glass.refresh_from(&one, &solid, false, |_| panic!("nothing needs the wallpaper"));
        assert_eq!(glass.wallpaper_accent(), None);
        // From solid to pictures and back keeps the colour of what is under the main display.
        glass.refresh_from(&one, &pictures, true, |_| vec![blue.clone()]).unwrap();
        glass.refresh_from(&one, &solid, true, |_| vec![blue.clone()]).unwrap();
        assert_eq!(glass.wallpaper_accent().as_deref(), Some("#1e5ac8"));
        assert_eq!(glass.work_done().0, 3, "the picture of the pictures look was not drawn again for the colour");
    }

    // A picture that could not be read -----------------------------------------------------------------------------

    /// Puts `bytes` in the file, and its last-written time back to `time`, so that nothing about the file but what it holds has changed.
    fn rewrite(path: &std::path::Path, bytes: &[u8], time: SystemTime) {
        std::fs::write(path, bytes).unwrap();
        std::fs::File::options().write(true).open(path).unwrap().set_modified(time).unwrap();
    }

    /// What the pages have been given, as a number and the look: it changes with everything that is published.
    fn shown(glass: &Glass) -> (u32, Option<Look>) {
        let inner = lock(&glass.inner);
        (inner.rev, inner.published.clone())
    }

    /// A wallpaper that is a solid colour with a clear hue, as a JPEG in a folder of its own.
    fn blue_wall(name: &str) -> Wallpaper {
        let mut picture = imaging::Image::new(320, 200);
        picture.bgra.chunks_exact_mut(4).for_each(|pixel| pixel.copy_from_slice(&[200, 90, 30, 255]));
        let path = scratch(name).join("wall.jpg");
        std::fs::write(&path, imaging::encode(&picture, false, Format::Jpeg).unwrap()).unwrap();
        Wallpaper { path: Some(path.to_string_lossy().into_owned()), position: Position::Fill, background: (0, 0, 0) }
    }

    #[test]
    fn a_read_that_did_not_work_waits_ten_seconds_for_the_first_try_and_a_minute_for_each_after_it() {
        let now = Instant::now();
        let secs = Duration::from_secs;
        assert_eq!(unread_after(None, 0, now), None, "a picture that was read is not waited for");
        assert_eq!(unread_after(None, 4, now), None, "and neither is one that was read at last");
        assert_eq!(unread_after(Some(-2003292336), 0, now), Some(Unread { tries: 1, retry_at: now + secs(10) }));
        assert_eq!(unread_after(Some(-2003292336), 1, now), Some(Unread { tries: 2, retry_at: now + secs(60) }));
        assert_eq!(unread_after(Some(-2003292336), 40, now), Some(Unread { tries: 41, retry_at: now + secs(60) }), "never faster than that");
        let unread = Unread::after(1, now);
        assert!(!unread.due(now + secs(9)) && unread.due(now + secs(10)) && unread.due(now + secs(500)));
    }

    #[test]
    fn a_picture_that_could_not_be_read_once_is_read_again_and_not_left_as_the_colour_of_the_desktop() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        for material in [Material::Frosted, Material::Liquid] {
            let wall = bright_wall(&format!("unread-once-{material:?}"), (1600, 1000));
            let path = std::path::PathBuf::from(wall.path.clone().unwrap());
            let picture = std::fs::read(&path).unwrap();
            // The file is half written when the first look comes, and whole a moment later, with the time that it had.
            std::fs::write(&path, b"half a picture").unwrap();
            let written = std::fs::metadata(&path).unwrap().modified().unwrap();
            let (glass, panes, start) = (Glass::default(), panes_of(material, Scheme::Dark), Instant::now());
            let look = |glass: &Glass, millis: u64| {
                glass.refresh_at(&one, &panes, false, start + Duration::from_millis(millis), |_| vec![wall.clone()], false)
            };
            assert!(look(&glass, 0).is_some(), "{material:?}");
            let colour = glass.image("bar", None).unwrap();
            assert_eq!(glass.work_done(), (1, 1), "{material:?}");
            rewrite(&path, &picture, written);
            assert!(look(&glass, 5_000).is_none(), "{material:?}: not yet");
            assert_eq!(glass.work_done(), (1, 1), "{material:?}: the first wait is ten seconds, and nothing is read before it is over");
            assert!(look(&glass, 10_500).is_some(), "{material:?}: the picture, which has been there all along, is published");
            assert_eq!(glass.work_done(), (2, 2), "{material:?}: read once more, and cut once more");
            assert_ne!(*glass.image("bar", None).unwrap(), *colour, "{material:?}: the bar shows the picture now");
            // What was read is not read again, and the wait is over.
            assert!(look(&glass, 900_000).is_none(), "{material:?}");
            assert_eq!(glass.work_done(), (2, 2), "{material:?}");
        }
    }

    #[test]
    fn a_picture_that_can_never_be_read_costs_one_try_a_minute_and_publishes_nothing() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let wall = bright_wall("unread-always", (1600, 1000));
        std::fs::write(wall.path.as_deref().unwrap(), b"never a picture").unwrap();
        let (glass, panes, start) = (Glass::default(), usual(Scheme::Dark), Instant::now());
        let look = |glass: &Glass, panes: &Panes, millis: u64| {
            glass.refresh_at(&one, panes, false, start + Duration::from_millis(millis), |_| vec![wall.clone()], false)
        };
        assert!(look(&glass, &panes, 0).is_some());
        assert!(look(&glass, &panes, 1_000).is_none());
        assert_eq!(glass.work_done(), (1, 1));
        // Something else changes meanwhile: the strips are cut again from what is held, and the time to try again is kept.
        let mut settings = Settings::default();
        settings.appearance.glass = GlassStep::Thin;
        let thin = Panes::of(&settings, Scheme::Dark, true);
        assert!(look(&glass, &thin, 3_000).is_some());
        assert_eq!(glass.work_done(), (1, 2), "cut again, not read again");
        // Ten seconds on it is read again, and is no better: the pages are not given a new picture of the same colour.
        let (published, bar) = (shown(&glass), glass.image("bar", None).unwrap());
        assert!(look(&glass, &thin, 10_500).is_none());
        assert_eq!(glass.work_done(), (2, 2), "read, and not cut");
        assert_eq!(shown(&glass), published, "nothing was published");
        assert!(Arc::ptr_eq(&bar, &glass.image("bar", None).unwrap()), "the picture the pages have is the one they had");
        // Then once a minute, and not between.
        for millis in [11_000, 30_000, 70_000] {
            assert!(look(&glass, &thin, millis).is_none());
            assert_eq!(glass.work_done().0, 2, "at {millis} ms");
        }
        assert!(look(&glass, &thin, 71_000).is_none());
        assert_eq!(glass.work_done(), (3, 2));
        assert!(look(&glass, &thin, 130_000).is_none());
        assert_eq!(glass.work_done().0, 3);
        assert!(look(&glass, &thin, 131_500).is_none());
        assert_eq!(glass.work_done(), (4, 2));
    }

    #[test]
    fn the_colour_of_the_wallpaper_is_looked_for_again_when_the_picture_could_not_be_read() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let wall = blue_wall("unread-accent");
        let path = std::path::PathBuf::from(wall.path.clone().unwrap());
        let picture = std::fs::read(&path).unwrap();
        std::fs::write(&path, b"half a picture").unwrap();
        let written = std::fs::metadata(&path).unwrap().modified().unwrap();
        let (glass, solid, start) = (Glass::default(), flat(Scheme::Dark), Instant::now());
        let look = |glass: &Glass, millis: u64| glass.refresh_at(&one, &solid, true, start + Duration::from_millis(millis), |_| vec![wall.clone()], false);
        look(&glass, 0);
        assert_eq!((glass.wallpaper_accent(), glass.work_done().0), (None, 1), "nothing but the colour of the desktop, which has no hue");
        rewrite(&path, &picture, written);
        look(&glass, 5_000);
        assert_eq!((glass.wallpaper_accent(), glass.work_done().0), (None, 1), "not yet");
        look(&glass, 10_500);
        assert!(glass.wallpaper_accent().is_some(), "the colour of the picture, which has been there all along");
        assert_eq!(glass.work_done().0, 2);
        look(&glass, 900_000);
        assert_eq!(glass.work_done().0, 2, "and not looked for again");
    }

    #[test]
    fn the_report_line_says_the_kind_the_strengths_and_the_sizes_of_the_copies_and_no_path() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let wall = bright_wall("line", (1600, 1000));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let (glass, liquid) = (Glass::default(), panes_of(Material::Liquid, Scheme::Dark));
        assert_eq!(glass.line(&liquid), "glass renders=0 cuts=0 kind=liquid bar=standard dock=standard rest=standard copies=none");
        glass.refresh_from(&one, &liquid, false, |_| vec![wall.clone()]).unwrap();
        assert_eq!(glass.line(&liquid), "glass renders=1 cuts=1 kind=liquid bar=standard dock=standard rest=standard copies=240x150+960x600");
        let mut settings = Settings::default();
        settings.appearance.material = Material::Frosted;
        settings.appearance.glass = GlassStep::Thin;
        settings.dock.glass = StripGlass::Solid;
        let frosted = Panes::of(&settings, Scheme::Dark, true);
        glass.refresh_from(&one, &frosted, false, |_| vec![wall.clone()]).unwrap();
        let line = glass.line(&frosted);
        assert_eq!(line, "glass renders=1 cuts=2 kind=frosted bar=thin dock=solid rest=thin copies=240x150+none");
        assert!(!line.contains("wowos-test") && !line.contains("wall.jpg"), "no path of the person's is in it");
    }

    // The colour of our own pictures --------------------------------------------------------------------------

    /// A picture of the painter at the size of the small copy (a display of 1920 by 1200 an eighth the size).
    fn painted(design: wowos_paint::Design, palette: wowos_paint::Palette, dark: bool) -> imaging::Image {
        let order = wowos_paint::Order { design, palette, dark, seed: 1, hue: 0, width: 240, height: 150 };
        let picture = wowos_paint::Picture::new(&order);
        let mut rows = vec![0u8; 240 * 150 * 3];
        assert_eq!(picture.rows(0, &mut rows), 150);
        let mut image = imaging::Image::new(240, 150);
        for (pixel, bgr) in image.bgra.chunks_exact_mut(4).zip(rows.chunks_exact(3)) {
            pixel.copy_from_slice(&[bgr[0], bgr[1], bgr[2], 255]);
        }
        image
    }

    /// The hue of a colour in degrees, and its chroma.
    fn hue_of([r, g, b]: [f64; 3]) -> (f64, f64) {
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = most - least;
        let hue = if chroma == 0.0 {
            0.0
        } else if most == r {
            60.0 * ((g - b) / chroma).rem_euclid(6.0)
        } else if most == g {
            60.0 * ((b - r) / chroma + 2.0)
        } else {
            60.0 * ((r - g) / chroma + 4.0)
        };
        (hue, chroma)
    }

    /// The designs whose pictures are too muted for a colour to be found in every one of them.
    const MUTED: [&str; 2] = ["ribbons", "sands"];

    #[test]
    fn the_colour_of_our_own_pictures_is_a_colour_of_their_set() {
        let mut seen = 0;
        for design in wowos_paint::designs() {
            for set in &design.palettes {
                for (dark, colours) in [(false, &set.light), (true, &set.dark)] {
                    let found = wallpaper::accent_of(&painted(design.design, set.palette, dark));
                    let what = format!("{} {} {}", design.word, set.word, if dark { "dark" } else { "light" });
                    let rgb = |colour: u32| [f64::from(colour >> 16 & 255), f64::from(colour >> 8 & 255), f64::from(colour & 255)];
                    let coloured: Vec<f64> = colours.iter().map(|colour| hue_of(rgb(*colour))).filter(|(_, chroma)| *chroma >= 24.0).map(|(hue, _)| hue).collect();
                    match found {
                        // A set of greys has no hue to take, and nothing that is not grey may come out as none, but for the designs whose pictures are
                        // muted: the strongest hue of a sand dune or of a dark ribbon is under the chroma that an accent is taken from (24 of 255),
                        // and where there is none the accent stays as it was. Measured over seeds 1 to 6: sands in the dark and in the rose set, some
                        // seeds of ribbons. What is found of them is tested all the same.
                        None => assert!(coloured.is_empty() || MUTED.contains(&design.word), "{what}: no colour found where the set has {coloured:?}"),
                        Some((r, g, b)) => {
                            let (hue, _) = hue_of([f64::from(r), f64::from(g), f64::from(b)]);
                            let near = |other: &f64| (hue - other).abs().min(360.0 - (hue - other).abs());
                            let nearest = coloured.iter().map(near).fold(f64::MAX, f64::min);
                            seen += 1;
                            assert!(nearest <= 30.0, "{what}: {r},{g},{b} is at {hue:.0} degrees, the set has {coloured:?}");
                        }
                    }
                }
            }
        }
        assert!(seen >= 24, "the colour of most of the pictures was found: {seen}");
    }

    #[test]
    fn the_text_is_judged_on_the_soft_copy_whatever_the_kind_of_glass() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let key = picture("a");
        let views = vec![View { display: one.bounds()[0], source: key.clone() }];
        // Soft copy white, clear copy black: what the glass is cut from is not what the text is judged on.
        let (white, black) = (GlassSource::plain((255, 255, 255)), GlassSource::plain((0, 0, 0)));
        let held = Held { blurred: Arc::new(white), clear: Some(Arc::new(black)), unread: None };
        let copies: Copies = vec![(key, held)];
        let strips = Strips::of(&one).unwrap();
        for kind in [Material::Liquid, Material::Frosted] {
            let cuts = cut(&views, &copies, &strips, &Schemes::default(), &panes_of(kind, Scheme::Dark));
            assert_eq!((cuts.schemes.bars.clone(), cuts.schemes.dock), (vec![Scheme::Light], Scheme::Light), "{kind:?}: a white wallpaper wants dark text");
            assert!(cuts.bars[0].is_some() && cuts.dock.is_some());
        }
    }

    // The edges that the glass has always had to keep ---------------------------------------------------------

    #[test]
    fn a_wallpaper_that_cannot_be_read_gives_pictures_of_the_colour_of_the_desktop_in_both_kinds() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let broken = scratch("broken").join("not-a-picture.jpg");
        std::fs::write(&broken, b"this is not a picture").unwrap();
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let display = one.bounds()[0];
        for path in [Some(broken.to_string_lossy().into_owned()), Some(r"C:\no\such\folder\picture.jpg".to_owned())] {
            for kind in [Material::Liquid, Material::Frosted] {
                let wall = Wallpaper { path: path.clone(), position: Position::Fill, background: (30, 90, 200) };
                let (glass, panes) = (Glass::default(), panes_of(kind, Scheme::Dark));
                let made = glass.refresh_from(&one, &panes, false, |_| vec![wall.clone()]).unwrap();
                assert!(made.bars[0].image.is_some() && made.dock.image.is_some(), "{kind:?}: the strips have pictures");
                assert!(glass.backdrop("panel", display, PxRect::from_size(100, 100, 300, 200), panes.rest()).is_some(), "{kind:?}");
                assert_eq!(glass.wallpaper_accent().as_deref(), Some("#1e5ac8"), "{kind:?}: the colour behind the picture is a colour too");
            }
        }
    }

    #[test]
    fn a_dock_that_stands_upright_is_cut_tall_in_both_kinds() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let mut settings = Settings::default();
        settings.dock.position = DockPosition::Left;
        let upright = screens(pretend(&ONE), &settings, None);
        let strip = Strips::of(&upright).unwrap().dock;
        assert!(strip.height() > strip.width(), "the dock window stands upright: {strip:?}");
        let height = |png: &[u8]| u32::from_be_bytes(png[20..24].try_into().unwrap());
        for (kind, copy) in [(Material::Liquid, 2), (Material::Frosted, 8)] {
            let glass = Glass::default();
            let made = glass.refresh_from(&upright, &panes_of(kind, Scheme::Dark), false, |_| vec![colour_wall((120, 140, 160))]).unwrap();
            assert!(made.dock.image.is_some());
            let png = glass.image("dock", None).unwrap();
            let whole = ((strip.width() as u32).div_ceil(copy), (strip.height() as u32).div_ceil(copy));
            let size = (png_width(&png), height(&png));
            if kind == Material::Liquid && whole.0 * whole.1 > wallpaper::MOST_LIQUID_PIXELS {
                // Liquid glass has at most so many pixels, and keeps the shape: tall, as tall as the window is.
                let (shape, wanted) = (f64::from(size.1) / f64::from(size.0), f64::from(whole.1) / f64::from(whole.0));
                assert!(size.0 * size.1 <= wallpaper::MOST_LIQUID_PIXELS && (shape / wanted - 1.0).abs() < 0.05, "{kind:?}: {size:?} of {whole:?}");
            } else {
                assert_eq!(size, whole, "{kind:?}");
            }
        }
    }

    #[test]
    fn a_slideshow_that_changes_the_picture_leaves_what_is_open_its_own_picture() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let (first, second) = (bright_wall("slides-a", (1600, 1000)), colour_wall((10, 20, 30)));
        let one = screens(pretend(&ONE), &Settings::default(), None);
        let display = one.bounds()[0];
        let (glass, panes) = (Glass::default(), panes_of(Material::Liquid, Scheme::Dark));
        glass.refresh_from(&one, &panes, false, |_| vec![first.clone()]).unwrap();
        let rect = PxRect::from_size(300, 200, 400, 500);
        let open = glass.backdrop("panel", display, rect, panes.rest()).unwrap();
        let query = open.split_once('?').map(|(_, query)| query.to_owned());
        let shown = glass.served("/panel", query.as_deref()).unwrap();
        // The wallpaper changes: the copies are made again, the strips have new pictures, and the panel that is open has the one it had.
        let made = glass.refresh_from(&one, &panes, false, |_| vec![second.clone()]).unwrap();
        assert!(made.bars[0].rev > 1);
        assert_eq!(glass.served("/panel", query.as_deref()).as_deref(), Some(&*shown));
        // What opens next lies on the new wallpaper.
        let next = glass.backdrop("panel", display, rect, panes.rest()).unwrap();
        assert_ne!(*glass.served("/panel", next.split_once('?').map(|(_, query)| query)).unwrap(), *shown);
    }

    // The quick PNG --------------------------------------------------------------------------------------------

    #[test]
    fn the_checksums_of_the_png_are_the_standard_ones() {
        // The chunk that ends every PNG has one checksum that is known by heart, and the zlib checksum has the example of its description.
        assert_eq!(crc32(&[b"IEND"]), 0xae42_6082);
        assert_eq!(crc32(&[b"IE", b"ND"]), 0xae42_6082, "in parts, as a chunk is");
        assert_eq!(crc32(&[]), 0);
        assert_eq!(adler32(b"Wikipedia"), 0x11e6_0398);
        assert_eq!(adler32(&[]), 1);
        // More than the run in which the sums are not reduced: the same as the long way.
        let long: Vec<u8> = (0..70_000u32).map(|n| (n.wrapping_mul(2_654_435_761) >> 24) as u8).collect();
        let (mut a, mut b) = (1u64, 0u64);
        for byte in &long {
            a = (a + u64::from(*byte)) % 65521;
            b = (b + a) % 65521;
        }
        assert_eq!(adler32(&long), ((b << 16) | a) as u32);
    }

    /// The pixels of a PNG as Windows reads them: blue, green, red, alpha.
    fn read_png(name: &str, png: &[u8]) -> (u32, u32, Vec<u8>) {
        use windows::Win32::Foundation::GENERIC_READ;
        use windows::Win32::Graphics::Imaging::{GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand};
        let path = scratch(name).join("picture.png");
        std::fs::write(&path, png).unwrap();
        let factory = imaging::factory().unwrap();
        // SAFETY: plain COM calls on objects made here; the buffer is as large as the stride and the height say.
        unsafe {
            let decoder = factory
                .CreateDecoderFromFilename(&windows::core::HSTRING::from(path.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
                .unwrap();
            let frame = decoder.GetFrame(0).unwrap();
            let (mut width, mut height) = (0u32, 0u32);
            frame.GetSize(&mut width, &mut height).unwrap();
            let converter = factory.CreateFormatConverter().unwrap();
            converter.Initialize(&frame, &GUID_WICPixelFormat32bppBGRA, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom).unwrap();
            let mut pixels = vec![0u8; (width * height * 4) as usize];
            converter.CopyPixels(std::ptr::null(), width * 4, &mut pixels).unwrap();
            (width, height, pixels)
        }
    }

    #[test]
    fn a_picture_written_the_quick_way_is_read_back_by_windows_as_the_same_pixels() {
        let _com = wowos_shell::com::ComGuard::apartment();
        // From one pixel to a picture whose lines are several blocks of the zlib stream long (900 x 250 x 3 is 675,000 bytes), and a width that
        // is not a multiple of anything.
        for (width, height) in [(1u32, 1u32), (3, 2), (37, 29), (300, 250), (901, 251)] {
            let mut image = imaging::Image::new(width, height);
            for (at, pixel) in image.bgra.chunks_exact_mut(4).enumerate() {
                let n = (at as u32).wrapping_mul(2_654_435_761);
                pixel.copy_from_slice(&[(n >> 8) as u8, (n >> 16) as u8, (n >> 24) as u8, 255]);
            }
            let png = png_of(&image).unwrap();
            assert_eq!(png_width(&png), width);
            let (w, h, back) = read_png(&format!("png-{width}"), &png);
            assert_eq!((w, h), (width, height));
            assert!(back == image.bgra, "{width} by {height}: not the pixels that were written");
            // The signature, the header, the data (zlib header, a header for each block, the lines, the checksum) with its framing, the end.
            let lines = (1 + width as usize * 3) * height as usize;
            assert_eq!(png.len(), 8 + 25 + (12 + 2 + lines.div_ceil(65535) * 5 + lines + 4) + 12);
        }
        // The alpha is not written, and a picture that is not one is none.
        let mut clear = imaging::Image::new(2, 2);
        clear.bgra.chunks_exact_mut(4).for_each(|pixel| pixel.copy_from_slice(&[9, 8, 7, 0]));
        assert_eq!(read_png("png-alpha", &png_of(&clear).unwrap()).2, [9, 8, 7, 255].repeat(4));
        assert!(png_of(&imaging::Image::new(0, 4)).is_none() && png_of(&imaging::Image::new(4, 0)).is_none());
        assert!(png_of(&imaging::Image { width: 4, height: 4, bgra: vec![0; 10] }).is_none(), "fewer pixels than the size says");
    }

    // What it costs ---------------------------------------------------------------------------------------------

    /// Memory held by this process now and at its peak, in bytes: the working set; and the most that it has had committed.
    fn working_set() -> (usize, usize, usize) {
        #[repr(C)]
        struct Counters {
            size: u32,
            faults: u32,
            peak: usize,
            now: usize,
            rest: [usize; 6],
        }
        windows::core::link!("kernel32.dll" "system" fn K32GetProcessMemoryInfo(process: isize, counters: *mut Counters, size: u32) -> i32);
        let mut counters = Counters { size: size_of::<Counters>() as u32, faults: 0, peak: 0, now: 0, rest: [0; 6] };
        // SAFETY: the structure is the one the call fills, and says how large it is; the handle is the pseudo handle of this process.
        unsafe { K32GetProcessMemoryInfo(-1, &mut counters, counters.size) };
        (counters.now, counters.peak, counters.rest[5])
    }

    /// For the lead and for whoever changes the glass: how long each piece of work takes on a wallpaper of the painter at two sizes of display,
    /// and what it holds. Prints; nothing is asserted. The goal: a backdrop of liquid glass is there at most 5 ms later than one of frosted
    /// glass at the usual strength, which is today's. In a build with optimisation:
    /// `cargo test -p wowos --release -- --ignored --nocapture the_glass_takes`
    #[test]
    #[ignore = "measures, and writes a wallpaper into the temporary folder"]
    fn the_glass_takes() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let best = |runs: usize, mut work: Box<dyn FnMut() + '_>| {
            (0..runs)
                .map(|_| {
                    let started = std::time::Instant::now();
                    work();
                    started.elapsed().as_secs_f64() * 1000.0
                })
                .fold(f64::MAX, f64::min)
        };
        for (width, height, scale) in [(1920u32, 1200u32, 1.25f64), (3840, 2160, 1.5)] {
            let order = wowos_paint::Order { design: wowos_paint::Design::Haze, palette: wowos_paint::Palette::Blue, dark: true, seed: 3, hue: 0, width, height };
            let picture = wowos_paint::Picture::new(&order);
            let mut rows = vec![0u8; (width * height * 3) as usize];
            picture.rows(0, &mut rows);
            let mut image = imaging::Image::new(width, height);
            for (pixel, bgr) in image.bgra.chunks_exact_mut(4).zip(rows.chunks_exact(3)) {
                pixel.copy_from_slice(&[bgr[0], bgr[1], bgr[2], 255]);
            }
            let path = scratch(&format!("times-{width}")).join("wall.jpg");
            std::fs::write(&path, imaging::encode(&image, false, Format::Jpeg).unwrap()).unwrap();
            let wall = Wallpaper { path: Some(path.to_string_lossy().into_owned()), position: Position::Fill, background: (0, 0, 0) };
            let on = screens(pretend(&[(width as i32, height as i32, scale)]), &Settings::default(), None);
            let display = on.bounds()[0];
            println!("--- {width} by {height}, scale {scale}");

            let held = working_set().0;
            let (frosted, liquid) = (panes_of(Material::Frosted, Scheme::Dark), panes_of(Material::Liquid, Scheme::Dark));
            // A new wallpaper: read, copies made, strips cut and written. Each time on a glass of its own, so that nothing is held.
            let new_wallpaper = |panes: &Panes| best(5, Box::new(|| drop(Glass::default().refresh_from(&on, panes, false, |_| vec![wall.clone()]).unwrap())));
            println!("a new wallpaper: frosted {:6.1} ms   liquid {:6.1} ms", new_wallpaper(&frosted), new_wallpaper(&liquid));
            println!(
                "  of which the copies only: soft {:6.1}   both {:6.1}   clear alone {:6.1}",
                best(5, Box::new(|| drop(GlassSource::render(&wall, display, display)))),
                best(5, Box::new(|| drop(GlassSource::render_both(&wall, display, display)))),
                best(5, Box::new(|| drop(GlassSource::render_clear(&wall, display, display)))),
            );
            // Changes of the glass, on a glass that holds what it holds.
            let glass = Glass::default();
            glass.refresh_from(&on, &frosted, false, |_| vec![wall.clone()]).unwrap();
            let kind = best(1, Box::new(|| drop(glass.refresh_from(&on, &liquid, false, |_| vec![wall.clone()]).unwrap())));
            println!("held after liquid: {:.1} MB more than before, {}", (working_set().0 as f64 - held as f64) / 1_048_576.0, glass.line(&liquid));
            let to_frosted = best(1, Box::new(|| drop(glass.refresh_from(&on, &frosted, false, |_| vec![wall.clone()]).unwrap())));
            let mut steps = Vec::new();
            for step in [GlassStep::Dense, GlassStep::Clear, GlassStep::Thin, GlassStep::Standard] {
                let mut settings = Settings::default();
                settings.appearance.glass = step;
                glass.refresh_from(&on, &liquid, false, |_| vec![wall.clone()]);
                let panes = Panes::of(&settings, Scheme::Dark, true);
                steps.push(best(1, Box::new(|| drop(glass.refresh_from(&on, &panes, false, |_| vec![wall.clone()])))));
            }
            println!("a change of kind: to liquid {kind:6.1} ms (reads the picture for the clear copy)   to frosted {to_frosted:6.1} ms");
            println!("a change of strength, four in a row: {steps:.1?} ms");
            // What opens: a menu, the hub and Search, as large as they are at this scale.
            glass.refresh_from(&on, &liquid, false, |_| vec![wall.clone()]);
            let css = |w: f64, h: f64| PxRect::from_size(40, 36, (w * scale) as i32, (h * scale) as i32);
            println!("what opens, at the usual strength, frosted (today's) against liquid:");
            let share = |part: i32| PxRect::from_size(10, 10, display.width() * part / 100, display.height() * part / 100);
            let opens = [
                ("a menu 260x320", css(260.0, 320.0)),
                ("the hub 400x600", css(400.0, 600.0)),
                ("Search 736x576", css(736.0, 576.0)),
                ("Quick Preview 60 %", share(60)),
                ("Quick Preview 90 %", share(90)),
            ];
            // Liquid glass as it was cut before it was held to `MOST_LIQUID_PIXELS`: from the clear copy at half the size of the glass, held, written.
            let held_copies = lock(&glass.inner).copies[0].1.clone();
            let make = glass_steps::make(liquid.rest(), Surface::Panel).unwrap();
            for (what, rect) in opens {
                let cut = |pane: Pane| best(15, Box::new(|| drop(glass.backdrop("panel", display, rect, pane).unwrap())));
                let (frosted_ms, liquid_ms) = (cut(Pane { material: Material::Frosted, ..liquid.rest() }), cut(liquid.rest()));
                let unlimited = best(
                    15,
                    Box::new(|| {
                        let copy = held_copies.of(Material::Liquid);
                        let mut image = copy.strip(rect, Material::Frosted);
                        glass_steps::hold_under(&mut image, &make, copy.around(rect));
                        drop(png_of(&image));
                    }),
                );
                println!(
                    "  {what:18} frosted {frosted_ms:6.2} ms   liquid before the limit {unlimited:6.2} ms   liquid now {liquid_ms:6.2} ms   ({:+.2} ms against frosted)",
                    liquid_ms - frosted_ms
                );
            }
            // What 0.3.0 added. Search as large as it can be made (the widest box, with the preview beside the list, and twelve rows):
            // its window is larger than before, so the picture behind it is too, and liquid glass is cut at the pixels it is held to. And the
            // App Grid over the whole display, at each darkness that is cut (a plain one is cut for at no cost, because there is none).
            let largest = {
                let mut search = wowos_shell::model::SearchSettings::default();
                (search.size, search.look, search.rows) = (wowos_shell::model::SearchSize::Large, wowos_shell::model::SearchLook::Preview, 12);
                wowos_shell::layout::search_box(display, scale, on.bar_bottom("D1"), &search).window
            };
            let cut = |pane: Pane| best(15, Box::new(|| drop(glass.backdrop("panel", display, largest, pane).unwrap())));
            let (frosted_ms, liquid_ms) = (cut(Pane { material: Material::Frosted, ..liquid.rest() }), cut(liquid.rest()));
            println!(
                "  Search at its largest, {} by {} pixels: frosted {frosted_ms:6.2} ms   liquid {liquid_ms:6.2} ms   ({:+.2} ms against frosted)",
                largest.width(),
                largest.height(),
                liquid_ms - frosted_ms
            );
            let whole = PxRect::new(display.left + 1, display.top + 1, display.right - 1, display.bottom - 1);
            let grid_pane = Pane { scheme: Scheme::Dark, material: Material::Frosted, step: GlassStep::Standard };
            for (word, darkness) in [("usual", GridDarkness::Usual), ("less", GridDarkness::Less)] {
                let ms = best(15, Box::new(|| drop(glass.backdrop_on("grid", display, whole, grid_pane, Surface::Grid(darkness)).unwrap())));
                println!("  the App Grid, {word} darkness, the whole display: {ms:6.2} ms");
            }
            // Where the time of the hub's backdrop goes: cut from the clear copy, held under the limit, written as PNG.
            let rect = css(400.0, 600.0);
            let held = lock(&glass.inner).copies.clone();
            let clear = glass.copies_for(&views(&[display], &[wall.clone()]), &[wall.clone()], &held, true, Instant::now()).remove(0).1;
            let (cut_image, pane) = (clear.of(Material::Liquid).strip(rect, Material::Liquid), liquid.rest());
            let cutting = best(15, Box::new(|| drop(clear.of(Material::Liquid).strip(rect, Material::Liquid))));
            let make = glass_steps::make(pane, Surface::Panel).unwrap();
            let holding = best(15, Box::new(|| glass_steps::hold_under(&mut cut_image.clone(), &make, clear.of(Material::Liquid).around(rect))));
            let windows_writes = best(15, Box::new(|| drop(imaging::encode(&cut_image, false, Format::Png).unwrap())));
            let writing = best(15, Box::new(|| drop(png_of(&cut_image).unwrap())));
            println!(
                "  the hub, {} pixels: cut {cutting:.2} ms, held {holding:.2} ms, written as PNG {writing:.2} ms ({} bytes; Windows takes {windows_writes:.2} ms for {})",
                cut_image.width * cut_image.height,
                png_of(&cut_image).unwrap().len(),
                imaging::encode(&cut_image, false, Format::Png).unwrap().len()
            );
            let (now, peak, committed) = working_set();
            let mb = |bytes: usize| bytes as f64 / 1_048_576.0;
            println!("working set now {:.1} MB, peak {:.1} MB, most committed {:.1} MB", mb(now), mb(peak), mb(committed));
        }
    }
}
