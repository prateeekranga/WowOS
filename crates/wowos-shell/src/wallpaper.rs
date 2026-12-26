//! The desktop wallpaper, and the copies of it that the glass surfaces show.
//!
//! A window that never becomes the active window cannot ask Windows to blur what is behind it, so
//! the bar and the dock show a picture of the wallpaper as it lies under them instead. That picture
//! is made here: the wallpaper laid out the way the desktop lays it out, shrunk, blurred and made a
//! little more colourful. It is redone only when the wallpaper or the display changes.
//!
//! There are two copies. The blurred one is small (an eighth of the display) and very soft: it is what frosted glass shows, what the
//! App Grid and All Windows lie on, and what decides whether the text on the bars is light or dark. The clear one is for liquid
//! glass, which bends what is behind it and so needs the picture to be there: half the size of the display and hardly blurred. The file is
//! opened once for both and read once for each (a decoded picture is never held to save the second reading: for a photograph it was no
//! faster, and for a large one it was 40 to 145 MB for a moment), and the clear one is held only while liquid glass is in use.
//!
//! The colour that the accent can be taken from is found in the small copy before it is blurred, and kept with it.

use std::os::windows::fs::MetadataExt;
use std::path::Path;

use windows::Win32::Foundation::{GENERIC_READ, RECT};
use windows::Win32::Graphics::Imaging::{IWICBitmapSource, IWICImagingFactory, WICDecodeMetadataCacheOnDemand, WICRect};
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::UI::Shell::{
    DESKTOP_WALLPAPER_POSITION, DWPOS_CENTER, DWPOS_FILL, DWPOS_FIT, DWPOS_SPAN, DWPOS_STRETCH, DWPOS_TILE,
    DesktopWallpaper, IDesktopWallpaper,
};
use windows::core::{HSTRING, Interface, PCWSTR, Result};

use crate::displays::holding;
use crate::files;
use crate::geometry::PxRect;
use crate::glass_around::{Around, Part};
use crate::imaging::{self, Image};
use crate::model::Material;
use crate::places::{self, DriveClass};
use crate::registry;
use crate::util::{from_wide, take_pwstr};

/// How the picture is laid out on a display.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Position {
    Center,
    Tile,
    Stretch,
    Fit,
    Fill,
    Span,
}

impl From<DESKTOP_WALLPAPER_POSITION> for Position {
    fn from(p: DESKTOP_WALLPAPER_POSITION) -> Self {
        match p {
            DWPOS_CENTER => Position::Center,
            DWPOS_TILE => Position::Tile,
            DWPOS_STRETCH => Position::Stretch,
            DWPOS_FIT => Position::Fit,
            DWPOS_SPAN => Position::Span,
            DWPOS_FILL => Position::Fill,
            _ => Position::Fill,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Wallpaper {
    /// Picture file, or `None` when the desktop is a plain colour. Windows' own copy of the picture when that has gone, or when the picture is
    /// on a place that may not answer or is kept online only and Windows has a copy: see `read_from`.
    pub path: Option<String>,
    pub position: Position,
    /// The colour behind or instead of the picture: red, green, blue.
    pub background: (u8, u8, u8),
}

/// The wallpaper on each of some displays, which are given by their bounds. All in one go, because each question
/// for it goes to Explorer.
pub fn current(displays: &[PxRect]) -> Result<Vec<Wallpaper>> {
    // SAFETY: COM calls with valid arguments; returned strings are freed by take_pwstr.
    unsafe {
        let desktop: IDesktopWallpaper = CoCreateInstance(&DesktopWallpaper, None, CLSCTX_ALL)?;

        // Each display can have its own picture. Explorer knows them by an id of its own, and says where each is;
        // one that is not attached now is nowhere.
        let mut ids: Vec<String> = Vec::new();
        let mut places: Vec<PxRect> = Vec::new();
        for i in 0..desktop.GetMonitorDevicePathCount().unwrap_or(0) {
            let Ok(id) = desktop.GetMonitorDevicePathAt(i) else { continue };
            let id = take_pwstr(id);
            let place: Option<RECT> = desktop.GetMonitorRECT(&HSTRING::from(id.as_str())).ok();
            ids.push(id);
            places.push(place.map(PxRect::from).unwrap_or_default());
            if displays.iter().all(|display| places.contains(display)) {
                break;
            }
        }

        let position = desktop.GetPosition().map(Position::from).unwrap_or(Position::Fill);
        let colour = desktop.GetBackgroundColor().map(|c| c.0).unwrap_or(0);
        let background = ((colour & 0xff) as u8, ((colour >> 8) & 0xff) as u8, ((colour >> 16) & 0xff) as u8);
        let on = |display: &PxRect| {
            // The one with the same bounds, which holds all of the display, or else the one that holds most of it.
            let path = match holding(&places, *display) {
                Some(at) => desktop.GetWallpaper(&HSTRING::from(ids[at].as_str())),
                None => desktop.GetWallpaper(PCWSTR::null()),
            };
            let path = path.ok().map(|p| take_pwstr(p)).filter(|p| !p.is_empty());
            let path = path.and_then(|p| file_for(&p));
            Wallpaper { path, position, background }
        };
        Ok(displays.iter().map(on).collect())
    }
}

/// What is known of the file of a picture, asked only of a place that answers at once.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kept {
    /// The file is there and its contents are on this computer.
    Here,
    /// There is no such file (or it is a folder, or Windows would not say).
    Gone,
    /// The file is there but its contents are kept elsewhere (online only), and reading it makes Windows fetch them.
    Elsewhere,
}

/// Which file the picture that Explorer names (`named`) is read from: that file, or Windows' own copy of it (`copy`, asked only when it is
/// needed). `place` says whether the place of `named` may not answer, and `kept` what the file there is like; it is only known for a place that
/// answers at once, because asking about the other waits as long as the network does.
pub(crate) fn read_from(place: DriveClass, kept: Option<Kept>, named: &str, copy: impl FnOnce() -> Option<String>) -> Option<String> {
    match (place, kept) {
        // Not even asked about: it may be a dead server, or a place that wakes up slowly. Windows' own copy is on this computer; the file
        // itself is the last thing to try, and is read where it is, with the wait that comes with it.
        (DriveClass::MayNotAnswer, _) => copy().or_else(|| Some(named.to_owned())),
        // Online only: reading it would make Windows fetch it, which can take long, cost data, or fail. A copy that Windows has is used first.
        (DriveClass::Local, Some(Kept::Elsewhere)) => copy().or_else(|| Some(named.to_owned())),
        // Not there, as far as can be told: only Windows' copy is left.
        (DriveClass::Local, Some(Kept::Gone)) => copy(),
        (DriveClass::Local, Some(Kept::Here) | None) => Some(named.to_owned()),
    }
}

/// What the file at `path` is like, for a path on a drive of this computer. Reads the attributes and not the contents, which does not make
/// Windows fetch a file that is kept online only.
fn kept_of(path: &str) -> Kept {
    match std::fs::metadata(path) {
        Ok(about) if about.is_file() && files::is_elsewhere(about.file_attributes()) => Kept::Elsewhere,
        Ok(about) if about.is_file() => Kept::Here,
        _ => Kept::Gone,
    }
}

/// The file to read the picture that Explorer names from. Nothing is asked of a file that may be a long way off or that Windows would have to
/// fetch, when Windows has a copy of it: `read_from` has the rules.
fn file_for(named: &str) -> Option<String> {
    let place = if places::remote_place(named).is_some() { DriveClass::MayNotAnswer } else { DriveClass::Local };
    let kept = (place == DriveClass::Local).then(|| kept_of(named));
    read_from(place, kept, named, || own_copy(named))
}

/// Where Windows notes which pictures it has copies of, and the most notes that are looked at.
const NOTES: &str = r"Control Panel\Desktop";
const MOST_NOTES: u32 = 32;

/// Windows' own copy of a picture that is not where it was. Windows draws the desktop from such copies, so a picture that has
/// been moved or deleted since is still on the screen; those that Windows Spotlight brings are deleted after a while by themselves.
fn own_copy(picture: &str) -> Option<String> {
    let copy = copy_of(picture, registry::read_number(NOTES, "TranscodedImageCount").unwrap_or(0), |note| registry::read_bytes(NOTES, note))?;
    let path = Path::new(&std::env::var_os("APPDATA")?).join(r"Microsoft\Windows\Themes").join(copy);
    path.is_file().then(|| path.to_string_lossy().into_owned())
}

/// The name of the file with the copy of `picture`. There is a numbered one for each display that has a picture of its own (`count`
/// of them), and one without a number for a picture that all displays have.
fn copy_of(picture: &str, count: u32, note: impl Fn(&str) -> Option<Vec<u8>>) -> Option<String> {
    let numbered = (0..count.min(MOST_NOTES)).map(|n| (format!("TranscodedImageCache_{n:03}"), format!("Transcoded_{n:03}")));
    numbered
        .chain([("TranscodedImageCache".to_owned(), "TranscodedWallpaper".to_owned())])
        .find(|(name, _)| note(name).and_then(|note| noted_picture(&note)).is_some_and(|noted| noted.eq_ignore_ascii_case(picture)))
        .map(|(_, file)| file)
}

/// The path of the picture that one of Windows' notes is about. The notes are not documented: a mark, the size of the file and of the
/// picture and the time it was written, 24 bytes in all, and then the path in a field of 260 characters.
fn noted_picture(note: &[u8]) -> Option<String> {
    const MARK: [u8; 4] = [0x7a, 0xc3, 0x01, 0x00];
    const START: usize = 24;
    const FIELD: usize = 260 * 2;
    let field = note.get(START..START + FIELD).filter(|_| note.starts_with(&MARK))?;
    let path = from_wide(&field.chunks_exact(2).map(|unit| u16::from_le_bytes([unit[0], unit[1]])).collect::<Vec<_>>());
    (!path.is_empty()).then_some(path)
}

/// Where the picture lands on a display: which part of the file is used and where on the display
/// it is drawn. All in whole pixels of the respective space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Layout {
    /// Part of the picture file: x, y, width, height.
    pub source: (f64, f64, f64, f64),
    /// Where that part is drawn on the display: x, y, width, height.
    pub target: (f64, f64, f64, f64),
}

/// Works out the layout for every mode except tiling.
pub(crate) fn layout(position: Position, picture: (u32, u32), display: (u32, u32)) -> Layout {
    let (pw, ph) = (picture.0 as f64, picture.1 as f64);
    let (dw, dh) = (display.0 as f64, display.1 as f64);
    match position {
        Position::Stretch => Layout { source: (0.0, 0.0, pw, ph), target: (0.0, 0.0, dw, dh) },
        Position::Fit => {
            // As large as possible with the whole picture visible; bars on two sides.
            let scale = (dw / pw).min(dh / ph);
            let (w, h) = (pw * scale, ph * scale);
            Layout { source: (0.0, 0.0, pw, ph), target: ((dw - w) / 2.0, (dh - h) / 2.0, w, h) }
        }
        Position::Center | Position::Tile => {
            // Actual size, centred; whatever does not fit is cut off.
            let (w, h) = (pw.min(dw), ph.min(dh));
            Layout { source: ((pw - w) / 2.0, (ph - h) / 2.0, w, h), target: ((dw - w) / 2.0, (dh - h) / 2.0, w, h) }
        }
        Position::Fill | Position::Span => {
            // As small as possible with the whole display covered; the overflow is cut off.
            let scale = (dw / pw).max(dh / ph);
            let (w, h) = (dw / scale, dh / scale);
            Layout { source: ((pw - w) / 2.0, (ph - h) / 2.0, w, h), target: (0.0, 0.0, dw, dh) }
        }
    }
}

/// Works out the layout on one display of a picture that spans all of them: it fills the rectangle around
/// them (`desktop`), and each display shows the part of it that lies there.
pub(crate) fn spanned(picture: (u32, u32), display: PxRect, desktop: PxRect) -> Layout {
    let whole = layout(Position::Fill, picture, size_of_rect(desktop));
    // Lengths on the screen as lengths in the picture.
    let across = |length: i32| f64::from(length) * whole.source.2 / f64::from(desktop.width().max(1));
    let down = |length: i32| f64::from(length) * whole.source.3 / f64::from(desktop.height().max(1));
    Layout {
        source: (
            whole.source.0 + across(display.left - desktop.left),
            whole.source.1 + down(display.top - desktop.top),
            across(display.width()),
            down(display.height()),
        ),
        target: (0.0, 0.0, f64::from(display.width()), f64::from(display.height())),
    }
}

/// The width and height of a rectangle, neither of them nothing.
fn size_of_rect(rect: PxRect) -> (u32, u32) {
    (rect.width().max(1) as u32, rect.height().max(1) as u32)
}

/// Which of the two copies a picture is. They are cut differently: the blurred one is soft all over, the interface stretches what is cut
/// from it, and it is held at 1024 pixels along a side; the clear one is not cut smaller than it is, but for the limit of liquid glass
/// (`MOST_LIQUID_PIXELS`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Blurred,
    Clear,
}

impl Kind {
    /// The most pixels along a side that a strip cut from a copy of this kind has: none is longer than any display is.
    fn most(self) -> u32 {
        match self {
            Kind::Blurred => 1024,
            Kind::Clear => 16384,
        }
    }
}

/// The most pixels that a picture of liquid glass has, however large the surface it is cut for: 40,000, which is 160 KB. Seen in the real
/// program on 25 December: the graphics process of the engine keeps a large reserve (11 to 31 MB more, and never given back) as soon as ONE
/// picture of more than about 180 KB is handed to it, whereas pictures of 154 and 174 KB changed nothing; the dock's strip had 345 KB and the
/// hub's backdrop 205. The program as a whole may take 250 MB. What is lost is nothing that can be seen, because the clear copy is blurred by
/// 3.2 physical pixels before it is cut, and a picture is cut in the shape of what it is for, so one pixel of it is some three physical
/// pixels on a display of 1920 by 1200 and some four on one of 3840 by 2160. Frosted glass is cut from the soft copy as it always was.
pub const MOST_LIQUID_PIXELS: u32 = 40_000;

/// The size `width` by `height` shrunk to at most `most` pixels, in the same shape, each side at least one pixel. Rounded down, so that the
/// product never goes over.
fn within((width, height): (u32, u32), most: u32) -> (u32, u32) {
    let pixels = u64::from(width) * u64::from(height);
    if pixels <= u64::from(most) {
        return (width, height);
    }
    let shrink = (f64::from(most) / pixels as f64).sqrt();
    (((f64::from(width) * shrink) as u32).max(1), ((f64::from(height) * shrink) as u32).max(1))
}

/// A small picture of one display's wallpaper: the blurred copy, or the clear one.
#[derive(Clone, Debug, PartialEq)]
pub struct GlassSource {
    image: Image,
    /// Set when there is a picture that could not be read, and the copy is only the colour of the desktop: what Windows said of it (an `HRESULT`).
    unread: Option<i32>,
    /// Physical display pixels per pixel of `image`.
    factor: f64,
    kind: Kind,
    /// The colour that the accent can be taken from, found before the blur: none where the picture has no clear hue, and in a copy
    /// that was not made to look for it.
    accent: Option<(u8, u8, u8)>,
    /// The colour around each place, for dark glass over something very bright. A desktop of one colour has them too, all alike: a bright
    /// one is made a little deeper, as a bright picture is. None only in what `plain` makes.
    around: Option<Around>,
}

/// How much smaller than the display the blurred copy is. It is blurred anyway, so nothing is lost.
const SHRINK: u32 = 8;
/// Strength of the blur: the standard deviation of the equivalent Gaussian, in physical pixels.
const BLUR_SIGMA: f64 = 48.0;
const SATURATION: f32 = 1.45;
/// The clear copy is half the size of the display, hardly blurred (3.2 physical pixels) and a little more colourful than the picture.
const CLEAR_SHRINK: u32 = 2;
const CLEAR_SIGMA: f64 = 3.2;
const CLEAR_SATURATION: f32 = 1.18;

impl GlassSource {
    /// Builds the blurred copy for a display with the given bounds. `desktop` is the rectangle around all
    /// displays, which matters to a picture that spans them. Needs COM on the calling thread.
    pub fn render(wallpaper: &Wallpaper, display: PxRect, desktop: PxRect) -> GlassSource {
        let ([small], unread) = paint(wallpaper, display, desktop, [SHRINK]);
        GlassSource { unread, ..GlassSource::blurred(small) }
    }

    /// The blurred copy and the clear one: the file is opened once, and read once for each. Needs COM.
    pub fn render_both(wallpaper: &Wallpaper, display: PxRect, desktop: PxRect) -> (GlassSource, GlassSource) {
        let ([small, half], unread) = paint(wallpaper, display, desktop, [SHRINK, CLEAR_SHRINK]);
        (GlassSource { unread, ..GlassSource::blurred(small) }, GlassSource { unread, ..GlassSource::clear(half) })
    }

    /// Only the clear copy, for a blurred one that is held already. Needs COM.
    pub fn render_clear(wallpaper: &Wallpaper, display: PxRect, desktop: PxRect) -> GlassSource {
        let ([half], unread) = paint(wallpaper, display, desktop, [CLEAR_SHRINK]);
        GlassSource { unread, ..GlassSource::clear(half) }
    }

    /// The colour of the wallpaper on a display, without the copies: for the accent while all glass is solid and nothing else needs the
    /// picture. Needs COM. With it, why the picture could not be read, when there is one that could not (see `unread`).
    pub fn accent_of_wallpaper(wallpaper: &Wallpaper, display: PxRect, desktop: PxRect) -> (Option<(u8, u8, u8)>, Option<i32>) {
        let ([small], unread) = paint(wallpaper, display, desktop, [SHRINK]);
        (accent_of(&small), unread)
    }

    fn blurred(mut canvas: Image) -> GlassSource {
        let accent = accent_of(&canvas);
        imaging::blur(&mut canvas, box_radius(BLUR_SIGMA / f64::from(SHRINK)));
        imaging::saturate(&mut canvas, SATURATION);
        let around = Around::of(&canvas);
        GlassSource { image: canvas, unread: None, factor: f64::from(SHRINK), kind: Kind::Blurred, accent, around }
    }

    fn clear(mut canvas: Image) -> GlassSource {
        imaging::blur(&mut canvas, box_radius(CLEAR_SIGMA / f64::from(CLEAR_SHRINK)));
        imaging::saturate(&mut canvas, CLEAR_SATURATION);
        let around = Around::of(&canvas);
        GlassSource { image: canvas, unread: None, factor: f64::from(CLEAR_SHRINK), kind: Kind::Clear, accent: None, around }
    }

    /// A plain colour, for when there is no wallpaper to read.
    pub fn plain(rgb: (u8, u8, u8)) -> GlassSource {
        GlassSource { image: Image::filled(4, 4, rgb), unread: None, factor: 1.0, kind: Kind::Blurred, accent: None, around: None }
    }

    /// The glass of `material` for one rectangle of the display (physical pixels, relative to the display's top-left corner). The result is
    /// small; the interface stretches it over the surface. Liquid glass has at most `MOST_LIQUID_PIXELS` of them, in the shape of the rectangle.
    pub fn strip(&self, rect: PxRect, material: Material) -> Image {
        let f = self.factor;
        let out = (((rect.width() as f64 / f).ceil() as u32).clamp(1, self.kind.most()), ((rect.height() as f64 / f).ceil() as u32).clamp(1, self.kind.most()));
        let (out_w, out_h) = if material == Material::Liquid { within(out, MOST_LIQUID_PIXELS) } else { out };
        let (x, y, w, h) = (rect.left as f64 / f, rect.top as f64 / f, rect.width() as f64 / f, rect.height() as f64 / f);
        match self.kind {
            Kind::Blurred => self.image.sample(x, y, w, h, out_w, out_h),
            Kind::Clear => cut_clear(&self.image, (x, y, w, h), (out_w, out_h)),
        }
    }

    /// What lies around the same rectangle, for the limit of dark glass (`glass_steps::hold_under`). None where it is not known.
    pub fn around(&self, rect: PxRect) -> Option<Part<'_>> {
        let (width, height) = (f64::from(self.image.width) * self.factor, f64::from(self.image.height) * self.factor);
        let around = self.around.as_ref()?;
        Some(around.part(f64::from(rect.left) / width, f64::from(rect.top) / height, f64::from(rect.width()) / width, f64::from(rect.height()) / height))
    }

    /// What Windows said when the picture could not be read, when there is a picture that could not be: the copy is then only the colour of
    /// the desktop, and is to be made again. None for a copy made from a picture, and for a desktop that has no picture.
    pub fn unread(&self) -> Option<i32> {
        self.unread
    }

    /// The colour of the wallpaper that the accent can be taken from, which only the blurred copy looks for.
    pub fn accent(&self) -> Option<(u8, u8, u8)> {
        self.accent
    }

    /// The size of the copy in pixels, for the report.
    pub fn size(&self) -> (u32, u32) {
        (self.image.width, self.image.height)
    }

    /// Average brightness under a rectangle of the display, 0 to 1.
    pub fn brightness(&self, rect: PxRect) -> f32 {
        let f = self.factor;
        let x = (rect.left.max(0) as f64 / f) as u32;
        let y = (rect.top.max(0) as f64 / f) as u32;
        let w = ((rect.width() as f64 / f).ceil() as u32).max(1);
        let h = ((rect.height() as f64 / f).ceil() as u32).max(1);
        self.image.brightness(x.min(self.image.width.saturating_sub(1)), y.min(self.image.height.saturating_sub(1)), w, h)
    }
}

/// The radius of the box blur that, run three times, matches a Gaussian of the given strength.
/// Three boxes of width w have variance 3 (w^2 - 1) / 12; solve for w = 2 r + 1.
pub(crate) fn box_radius(sigma: f64) -> u32 {
    let width = (4.0 * sigma * sigma + 1.0).sqrt();
    (((width - 1.0) / 2.0).round() as u32).max(1)
}

/// A picture file, or the part of it that is used, from which pictures of several sizes are scaled. The decoder is asked again for each size:
/// a decoded picture is not held for the second, which saves nothing for a JPEG (its decoder shrinks while it decodes) and for a large
/// picture is 40 to 145 MB for as long as the copies are made.
struct Source {
    factory: IWICImagingFactory,
    source: IWICBitmapSource,
}

impl Source {
    /// Opens `path`, cut to `crop` (x, y, width, height in the file's pixels) if there is one.
    fn open(path: &str, crop: Option<(u32, u32, u32, u32)>) -> Result<Source> {
        let factory = imaging::factory()?;
        // SAFETY: plain COM calls on objects made here, on this thread.
        unsafe {
            let decoder = factory.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
            let frame = decoder.GetFrame(0)?;
            let source: IWICBitmapSource = match crop {
                Some((x, y, w, h)) => {
                    let clipper = factory.CreateBitmapClipper()?;
                    clipper.Initialize(&frame, &WICRect { X: x as i32, Y: y as i32, Width: w as i32, Height: h as i32 })?;
                    clipper.cast()?
                }
                None => frame.cast()?,
            };
            Ok(Source { factory, source })
        }
    }

    /// The picture scaled to `width` by `height`, with straight alpha.
    fn scaled(&self, width: u32, height: u32) -> Result<Image> {
        // SAFETY: `source` was made on this thread's factory and is alive.
        unsafe { imaging::scale_source(&self.factory, &self.source, width, height) }
    }
}

/// A smooth resample of the part (`x`, `y`, `width`, `height`, in pixels of `image` and allowed to be fractional) of the clear copy into a
/// picture of `size`, as `Image::sample` makes it but with whole numbers: the places of the columns and of the rows are worked out once and
/// the mixing is done in 8 bits of weight, so that a strip for a panel takes a fraction of the time. A part that lies on whole pixels comes
/// out as the pixels it lies on, and flat stays flat.
fn cut_clear(image: &Image, (x, y, width, height): (f64, f64, f64, f64), (out_w, out_h): (u32, u32)) -> Image {
    let mut out = Image::new(out_w, out_h);
    if image.width == 0 || image.height == 0 {
        return out;
    }
    // Where a column or a row of the result lies on the copy: the two it is mixed from, and how much of the second, from 0 to 256.
    let places = |start: f64, length: f64, count: u32, last: u32| -> Vec<(usize, usize, u32)> {
        (0..count)
            .map(|at| {
                let from = (start + (f64::from(at) + 0.5) * length / f64::from(count) - 0.5).clamp(0.0, f64::from(last));
                let first = from.floor() as u32;
                (first as usize, (first + 1).min(last) as usize, ((from - f64::from(first)) * 256.0).round() as u32)
            })
            .collect()
    };
    let columns = places(x, width, out_w, image.width - 1);
    let stride = image.width as usize * 4;
    for (row, (first, second, down)) in places(y, height, out_h, image.height - 1).into_iter().enumerate() {
        let (above, below) = (&image.bgra[first * stride..(first + 1) * stride], &image.bgra[second * stride..(second + 1) * stride]);
        for (pixel, &(left, right, across)) in out.bgra[row * out_w as usize * 4..(row + 1) * out_w as usize * 4].chunks_exact_mut(4).zip(&columns) {
            for channel in 0..4 {
                let mix = |line: &[u8]| u32::from(line[left * 4 + channel]) * (256 - across) + u32::from(line[right * 4 + channel]) * across;
                pixel[channel] = ((mix(above) * (256 - down) + mix(below) * down + 32768) >> 16) as u8;
            }
        }
    }
    out
}

/// Draws the wallpaper of a display into every one of `canvases`, which are the display shrunk by the number of the same place in `shrinks`.
/// The file is opened once for all of them.
fn draw(canvases: &mut [Image], shrinks: &[u32], path: &str, position: Position, display: PxRect, desktop: PxRect) -> Result<()> {
    let picture = imaging::dimensions(path)?;
    if picture.0 == 0 || picture.1 == 0 {
        return Ok(());
    }

    if position == Position::Tile {
        // Shrink the whole picture once for each canvas, then repeat it from the top-left corner. A whole JPEG that is handed to the scaler is
        // shrunk by the decoder itself, which is faster by far and is what the blurred copy has always been made from.
        let source = Source::open(path, None)?;
        for (canvas, shrink) in canvases.iter_mut().zip(shrinks) {
            let shrink = f64::from(*shrink);
            let tile_w = ((picture.0 as f64 / shrink).round() as u32).max(1);
            let tile_h = ((picture.1 as f64 / shrink).round() as u32).max(1);
            let tile = source.scaled(tile_w, tile_h)?;
            let mut y = 0i32;
            while y < canvas.height as i32 {
                let mut x = 0i32;
                while x < canvas.width as i32 {
                    canvas.blit(&tile, x, y);
                    x += tile_w as i32;
                }
                y += tile_h as i32;
            }
        }
        return Ok(());
    }

    let l = if position == Position::Span { spanned(picture, display, desktop) } else { layout(position, picture, size_of_rect(display)) };
    let crop = (
        l.source.0.floor().max(0.0) as u32,
        l.source.1.floor().max(0.0) as u32,
        (l.source.2.round() as u32).clamp(1, picture.0),
        (l.source.3.round() as u32).clamp(1, picture.1),
    );
    let source = Source::open(path, Some(crop))?;
    for (canvas, shrink) in canvases.iter_mut().zip(shrinks) {
        let shrink = f64::from(*shrink);
        let out_w = ((l.target.2 / shrink).round() as u32).max(1);
        let out_h = ((l.target.3 / shrink).round() as u32).max(1);
        let part = source.scaled(out_w, out_h)?;
        canvas.blit(&part, (l.target.0 / shrink).round() as i32, (l.target.1 / shrink).round() as i32);
    }
    Ok(())
}

/// The wallpaper of a display as pictures that are the display made smaller by each of `shrinks`, behind or instead of which lies the
/// colour of the desktop. A picture that cannot be read is read from Windows' own copy of it, if there is one, and otherwise leaves the
/// colour, and the second answer says why (the code of the error), so that it can be tried again later: what has been drawn from a picture
/// that was only half written is not what the picture will be.
fn paint<const N: usize>(wallpaper: &Wallpaper, display: PxRect, desktop: PxRect, shrinks: [u32; N]) -> ([Image; N], Option<i32>) {
    paint_with(wallpaper, display, desktop, shrinks, own_copy)
}

/// `paint`, with `own` giving Windows' own copy of a picture.
fn paint_with<const N: usize>(
    wallpaper: &Wallpaper,
    display: PxRect,
    desktop: PxRect,
    shrinks: [u32; N],
    own: impl Fn(&str) -> Option<String>,
) -> ([Image; N], Option<i32>) {
    let (width, height) = size_of_rect(display);
    let blank = || shrinks.map(|shrink| Image::filled(width.div_ceil(shrink).max(1), height.div_ceil(shrink).max(1), wallpaper.background));
    let Some(path) = &wallpaper.path else { return (blank(), None) };
    let mut canvases = blank();
    let Err(error) = draw(&mut canvases, &shrinks, path, wallpaper.position, display, desktop) else { return (canvases, None) };
    // Windows draws the desktop from its own copy when the picture itself does not serve, and so can this. Drawn on canvases of their own, since
    // the failed read may have put a part of the picture on these. Nothing is logged here, and never the path (it is often the name of a
    // picture of the person's own): the glass says once that a picture could not be read, and not at each try.
    if let Some(copy) = own(path).filter(|copy| !copy.eq_ignore_ascii_case(path)) {
        let mut canvases = blank();
        if draw(&mut canvases, &shrinks, &copy, wallpaper.position, display, desktop).is_ok() {
            return (canvases, None);
        }
    }
    (blank(), Some(error.code().0))
}

/// How many hues the colour of a picture is counted in, each as wide as the next, the first one around red. A hue is looked for in a window
/// of three of them, so that a colour that lies on the edge of two is not split between them and beaten by a weaker one.
const HUES: usize = 24;
/// What counts as a colour of the picture: a pixel whose strongest channel is under `DARKEST` is nearly black, and one whose luma (0 to 255) is
/// over `LIGHTEST` is nearly white, and neither has a hue. The dark end is told by the strongest channel and not by luma, which blue and
/// violet have little of: a deep blue, a navy or a dark green is a colour of the picture.
const DARKEST: f32 = 28.0;
const LIGHTEST: f32 = 235.0;
/// The least colour, as the average chroma (the span from the weakest to the strongest channel, 0 to 255) of the pixels of the strongest hue,
/// that makes a picture one that has a hue at all. A grey with a cast is none.
const LEAST_CHROMA: f64 = 24.0;

/// The colour that a picture is known by: of the pixels that are neither nearly black nor nearly white, the hue that has the most colour in
/// it (each pixel weighing what its chroma is, and a hue being three of the 24 bins together, so that none is cut in two), and of that hue
/// the mean colour. None for a picture that has no hue worth the name: grey ones, and ones that are only dark or only light. It looks at a
/// small picture before it is blurred, because blurring mixes hues.
pub fn accent_of(image: &Image) -> Option<(u8, u8, u8)> {
    #[derive(Clone, Copy, Default)]
    struct Hue {
        weight: f64,
        count: u64,
        sum: [u64; 3],
    }
    let mut bins = [Hue::default(); HUES];
    for pixel in image.bgra.chunks_exact(4) {
        let (r, g, b) = (f32::from(pixel[2]), f32::from(pixel[1]), f32::from(pixel[0]));
        let (most, least) = (r.max(g).max(b), r.min(g).min(b));
        let chroma = most - least;
        let luma = 0.299 * r + 0.587 * g + 0.114 * b;
        if chroma <= 0.0 || most < DARKEST || luma > LIGHTEST {
            continue;
        }
        let angle = if most == r {
            ((g - b) / chroma).rem_euclid(6.0)
        } else if most == g {
            (b - r) / chroma + 2.0
        } else {
            (r - g) / chroma + 4.0
        };
        // Each bin is centred on a multiple of its width, so that red, which is at 0 degrees, is not cut in two.
        let at = (angle * (HUES as f32 / 6.0)).round() as usize % HUES;
        let bin = &mut bins[at];
        bin.weight += f64::from(chroma);
        bin.count += 1;
        for (sum, channel) in bin.sum.iter_mut().zip([pixel[2], pixel[1], pixel[0]]) {
            *sum += u64::from(channel);
        }
    }
    // The bin and its two neighbours, round the circle.
    let window = |at: usize| {
        [(at + HUES - 1) % HUES, at, (at + 1) % HUES].iter().fold(Hue::default(), |all, next| {
            let bin = bins[*next];
            Hue { weight: all.weight + bin.weight, count: all.count + bin.count, sum: [0, 1, 2].map(|channel| all.sum[channel] + bin.sum[channel]) }
        })
    };
    let strongest = (0..HUES).map(window).max_by(|a, b| a.weight.total_cmp(&b.weight)).filter(|hue| hue.count > 0)?;
    if strongest.weight / (strongest.count as f64) < LEAST_CHROMA {
        return None;
    }
    let mean = |sum: u64| ((sum + strongest.count / 2) / strongest.count) as u8;
    Some((mean(strongest.sum[0]), mean(strongest.sum[1]), mean(strongest.sum[2])))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::util::wide;

    /// One of Windows' notes, as it is in the registry.
    fn note(picture: &str) -> Vec<u8> {
        let mut note = vec![0x7a, 0xc3, 0x01, 0x00, 0xc0, 0xeb, 0x17, 0, 0, 0x0f, 0, 0, 0x70, 0x08, 0, 0];
        note.extend([0xac; 8]);
        note.extend(wide(picture).iter().flat_map(|unit| unit.to_le_bytes()));
        note.resize(24 + 520, 0);
        // The display it is for.
        note.extend(wide(r"\\?\DISPLAY#ONE").iter().flat_map(|unit| unit.to_le_bytes()));
        note.resize(800, 0);
        note
    }

    #[test]
    fn what_lies_around_a_cut_is_what_the_cut_shows() {
        // Four quarters of a display of 1600 by 1000, in four colours: whichever piece of glass is asked for, the colour around its places is the one it
        // shows there. So the piece that is cut and the part that is looked up are the same rectangle, across and down, on both copies.
        const QUARTERS: [[u8; 3]; 4] = [[230, 120, 40], [40, 120, 230], [40, 200, 90], [150, 40, 160]];
        let wall = |shrink: u32| {
            let mut image = Image::new(1600 / shrink, 1000 / shrink);
            let (width, height) = (image.width, image.height);
            for (at, pixel) in image.bgra.chunks_exact_mut(4).enumerate() {
                let (x, y) = (at as u32 % width, at as u32 / width);
                let [r, g, b] = QUARTERS[usize::from(x >= width / 2) + 2 * usize::from(y >= height / 2)];
                pixel.copy_from_slice(&[b, g, r, 255]);
            }
            image
        };
        for (name, copy) in [("blurred", GlassSource::blurred(wall(SHRINK))), ("clear", GlassSource::clear(wall(CLEAR_SHRINK)))] {
            // The middle of each quarter, pieces across two of them, and one that reaches past the edge of the display.
            let quarters = [(300, 150, 200, 200), (1100, 150, 200, 200), (300, 650, 200, 200), (1100, 650, 200, 200)];
            for (left, top, width, height) in quarters.into_iter().chain([(200, 200, 1200, 60), (300, 100, 60, 800), (1300, 700, 500, 500)]) {
                let rect = PxRect::from_size(left, top, width, height);
                for material in [Material::Frosted, Material::Liquid] {
                    let cut = copy.strip(rect, material);
                    let (across, down) = copy.around(rect).unwrap().places(cut.width as usize, cut.height as usize);
                    let mut line = Vec::new();
                    for (y, row) in down.iter().enumerate() {
                        copy.around(rect).unwrap().row(*row, &mut line);
                        for (x, column) in across.iter().enumerate() {
                            // Beside the lines between the quarters both are a mixture, each of its own kind.
                            let px = f64::from(left) + (x as f64 + 0.5) * f64::from(width) / across.len() as f64;
                            let py = f64::from(top) + (y as f64 + 0.5) * f64::from(height) / down.len() as f64;
                            if (px - 800.0).abs() < 200.0 || (py - 500.0).abs() < 200.0 {
                                continue;
                            }
                            let shown = &cut.bgra[(y * cut.width as usize + x) * 4..][..3];
                            let near = Part::at(&line, *column);
                            let apart = (0..3).map(|c| (i32::from(near[c]) - i32::from(shown[2 - c])).abs()).max().unwrap();
                            assert!(apart <= 6, "{name}, {material:?}, {rect:?} at {px},{py}: {near:?} around {shown:?}");
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn a_picture_that_has_gone_is_read_from_the_copy_that_windows_made_of_it() {
        let notes = |name: &str| match name {
            "TranscodedImageCache" => Some(note(r"C:\Pictures\Old one.jpg")),
            "TranscodedImageCache_000" => Some(note(r"C:\Pictures\Sea.jpg")),
            "TranscodedImageCache_001" => Some(note(r"C:\Pictures\Hills.jpg")),
            _ => None,
        };
        assert_eq!(copy_of(r"C:\Pictures\Sea.jpg", 2, notes).as_deref(), Some("Transcoded_000"));
        assert_eq!(copy_of(r"c:\pictures\hills.JPG", 2, notes).as_deref(), Some("Transcoded_001"));
        assert_eq!(copy_of(r"C:\Pictures\Old one.jpg", 2, notes).as_deref(), Some("TranscodedWallpaper"));
        // A picture that there is no copy of is not mistaken for another, and a note that is not there now is not looked at.
        assert_eq!(copy_of(r"C:\Pictures\Sea", 2, notes), None);
        assert_eq!(copy_of(r"C:\Pictures\Hills.jpg", 1, notes), None);
        assert_eq!(copy_of(r"C:\Pictures\Sea.jpg", u32::MAX, |_| None), None);
    }

    #[test]
    fn a_note_that_does_not_look_as_expected_says_nothing() {
        assert_eq!(noted_picture(&note("a.jpg")).as_deref(), Some("a.jpg"));
        assert_eq!(noted_picture(&note("")), None);
        assert_eq!(noted_picture(&note("a.jpg")[..300]), None);
        assert_eq!(noted_picture(&[]), None);
        let mut other = note("a.jpg");
        other[0] = 0;
        assert_eq!(noted_picture(&other), None);
        // A path that is too long for its field ends with it, and so is that of no picture that is asked for.
        assert_eq!(noted_picture(&note(&"x".repeat(400))).map(|path| path.len()), Some(260));
    }

    #[test]
    fn fill_crops_the_longer_side() {
        // A 4:3 picture on a 16:10 display: full width, top and bottom cut.
        let l = layout(Position::Fill, (4000, 3000), (1920, 1200));
        assert_eq!(l.target, (0.0, 0.0, 1920.0, 1200.0));
        assert_eq!(l.source.0, 0.0);
        assert_eq!(l.source.2, 4000.0);
        assert_eq!(l.source.3, 2500.0);
        assert_eq!(l.source.1, 250.0);
    }

    #[test]
    fn fit_leaves_bars() {
        // A wide picture on a 16:10 display: full width, bars above and below.
        let l = layout(Position::Fit, (2000, 500), (1920, 1200));
        assert_eq!(l.source, (0.0, 0.0, 2000.0, 500.0));
        assert_eq!(l.target, (0.0, 360.0, 1920.0, 480.0));
    }

    #[test]
    fn a_picture_that_spans_two_displays_shows_each_its_part() {
        // Two displays side by side, together 32:9, and a picture of just that shape.
        let left = PxRect::new(0, 0, 1920, 1080);
        let right = PxRect::new(1920, 0, 3840, 1080);
        let desktop = PxRect::new(0, 0, 3840, 1080);
        assert_eq!(spanned((7680, 2160), left, desktop).source, (0.0, 0.0, 3840.0, 2160.0));
        let l = spanned((7680, 2160), right, desktop);
        assert_eq!((l.source, l.target), ((3840.0, 0.0, 3840.0, 2160.0), (0.0, 0.0, 1920.0, 1080.0)));
        // One that is too tall loses its top and bottom, over the whole of it and not on each display.
        assert_eq!(spanned((3840, 2160), right, desktop).source, (1920.0, 540.0, 1920.0, 1080.0));
        // The main display need not be the one furthest to the left or at the top.
        let high = PxRect::new(-1920, -1080, 0, 0);
        let desktop = PxRect::new(-1920, -1080, 1920, 1080);
        assert_eq!(spanned((3840, 2160), high, desktop).source, (0.0, 0.0, 1920.0, 1080.0));
        assert_eq!(spanned((3840, 2160), left, desktop).source, (1920.0, 1080.0, 1920.0, 1080.0));
    }

    #[test]
    fn on_one_display_a_picture_that_spans_it_fills_it() {
        let display = PxRect::new(0, 0, 1920, 1200);
        for picture in [(4000, 3000), (800, 600), (5000, 700)] {
            assert_eq!(spanned(picture, display, display), layout(Position::Fill, picture, (1920, 1200)));
        }
        // Nothing to divide by is no reason to fail.
        assert!(spanned((800, 600), PxRect::default(), PxRect::default()).source.0.is_finite());
    }

    #[test]
    fn stretch_uses_everything() {
        let l = layout(Position::Stretch, (800, 600), (1920, 1200));
        assert_eq!(l.source, (0.0, 0.0, 800.0, 600.0));
        assert_eq!(l.target, (0.0, 0.0, 1920.0, 1200.0));
    }

    #[test]
    fn center_keeps_actual_size() {
        // Smaller than the display: centred with a border.
        let small = layout(Position::Center, (800, 600), (1920, 1200));
        assert_eq!(small.source, (0.0, 0.0, 800.0, 600.0));
        assert_eq!(small.target, (560.0, 300.0, 800.0, 600.0));
        // Larger than the display: the middle is shown.
        let large = layout(Position::Center, (3000, 2000), (1920, 1200));
        assert_eq!(large.source, (540.0, 400.0, 1920.0, 1200.0));
        assert_eq!(large.target, (0.0, 0.0, 1920.0, 1200.0));
    }

    #[test]
    fn box_radius_matches_the_gaussian() {
        // Width 2r + 1 = 13 gives sigma = sqrt(3 * 168 / 12) = 6.48, the closest to 6.
        assert_eq!(box_radius(6.0), 6);
        assert_eq!(box_radius(0.1), 1);
        assert_eq!(box_radius(2.45), 2);
    }

    // The copies ------------------------------------------------------------------------------------------------

    /// A picture that is not flat anywhere and not the same on any two rows: a gradient with grain, as a photograph is.
    fn textured(width: u32, height: u32) -> Image {
        let mut image = Image::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let grain = (x.wrapping_mul(2_654_435_761) ^ y.wrapping_mul(40_503)).wrapping_mul(2_246_822_519) >> 27;
                let at = ((y * width + x) * 4) as usize;
                let block = ((x / 40 + y / 40) % 2) * 60;
                let (r, g, b) = (x * 195 / width + block, y * 195 / height + block, 195 - (x + y) * 195 / (width + height) + block);
                image.bgra[at..at + 4].copy_from_slice(&[(b + grain).min(255) as u8, (g + grain).min(255) as u8, (r + grain).min(255) as u8, 255]);
            }
        }
        image
    }

    /// A folder of its own for one test, with a picture of the size given in it, as a JPEG.
    fn picture_file(name: &str, width: u32, height: u32) -> String {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-wallpaper-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("picture.jpg");
        std::fs::write(&path, imaging::encode(&textured(width, height), false, imaging::Format::Jpeg).unwrap()).unwrap();
        path.to_string_lossy().into_owned()
    }

    /// The blurred copy as it was made before there was a second one: the picture read on its own, drawn at an eighth of the size of the
    /// display, blurred and made more colourful. Kept here as the yardstick that the blurred copy has not changed by a byte.
    fn blurred_the_old_way(wall: &Wallpaper, display: PxRect, desktop: PxRect) -> Image {
        let size = size_of_rect(display);
        let mut canvas = Image::filled(size.0.div_ceil(8).max(1), size.1.div_ceil(8).max(1), wall.background);
        let path = wall.path.as_deref().unwrap();
        let picture = imaging::dimensions(path).unwrap();
        if wall.position == Position::Tile {
            let (tile_w, tile_h) = (((picture.0 as f64 / 8.0).round() as u32).max(1), ((picture.1 as f64 / 8.0).round() as u32).max(1));
            let tile = imaging::load_scaled(path, None, tile_w, tile_h).unwrap();
            for y in (0..canvas.height as i32).step_by(tile_h as usize) {
                for x in (0..canvas.width as i32).step_by(tile_w as usize) {
                    canvas.blit(&tile, x, y);
                }
            }
        } else {
            let l = if wall.position == Position::Span { spanned(picture, display, desktop) } else { layout(wall.position, picture, size) };
            let crop = (
                l.source.0.floor().max(0.0) as u32,
                l.source.1.floor().max(0.0) as u32,
                (l.source.2.round() as u32).clamp(1, picture.0),
                (l.source.3.round() as u32).clamp(1, picture.1),
            );
            let part = imaging::load_scaled(path, Some(crop), ((l.target.2 / 8.0).round() as u32).max(1), ((l.target.3 / 8.0).round() as u32).max(1)).unwrap();
            canvas.blit(&part, (l.target.0 / 8.0).round() as i32, (l.target.1 / 8.0).round() as i32);
        }
        imaging::blur(&mut canvas, box_radius(48.0 / 8.0));
        imaging::saturate(&mut canvas, 1.45);
        canvas
    }

    #[test]
    fn the_blurred_copy_is_what_it_was_by_the_byte_however_it_is_made() {
        let _com = crate::com::ComGuard::multithreaded();
        let display = PxRect::new(0, 0, 1000, 640);
        // A picture of another shape than the display, one smaller than it, and one of its own shape.
        for (name, size) in [("wide", (1700, 600)), ("small", (500, 300)), ("same", (1000, 640))] {
            let path = picture_file(name, size.0, size.1);
            for position in [Position::Fill, Position::Fit, Position::Stretch, Position::Center, Position::Tile, Position::Span] {
                let wall = Wallpaper { path: Some(path.clone()), position, background: (9, 40, 70) };
                let old = blurred_the_old_way(&wall, display, display);
                let (alone, both) = (GlassSource::render(&wall, display, display), GlassSource::render_both(&wall, display, display).0);
                assert!(alone.image == old, "{name} {position:?}: made alone, it is not what it was");
                assert!(both.image == old, "{name} {position:?}: made together with the clear copy, it is not what it was");
            }
        }
    }

    #[test]
    fn the_clear_copy_is_half_the_display_and_hardly_blurred() {
        let _com = crate::com::ComGuard::multithreaded();
        let display = PxRect::new(0, 0, 1001, 641);
        let wall = Wallpaper { path: Some(picture_file("clear", 1700, 600)), position: Position::Fill, background: (0, 0, 0) };
        let (blurred, clear) = GlassSource::render_both(&wall, display, display);
        assert_eq!(blurred.size(), (126, 81), "an eighth of the display, rounded up");
        assert_eq!(clear.size(), (501, 321), "half of it, rounded up");
        // Hardly blurred: the edges of the squares in the picture are still edges, which in the soft copy are gone.
        let steepest = |copy: &GlassSource| {
            let row: Vec<i32> = copy.image.bgra[..copy.image.width as usize * 4].chunks_exact(4).map(|pixel| i32::from(pixel[0])).collect();
            row.windows(2).map(|w| (w[1] - w[0]).unsigned_abs()).max().unwrap()
        };
        assert!(steepest(&clear) >= 15 && steepest(&blurred) <= 6, "{} against {}", steepest(&clear), steepest(&blurred));
        // Only the clear copy, for a soft one that is held already: the same as the one made together with it.
        let alone = GlassSource::render_clear(&wall, display, display);
        assert!(alone.image == clear.image, "the clear copy is the same however it is asked for");
        assert_eq!(alone.accent(), None, "the colour that the accent is taken from is only looked for in the soft copy");
        assert_eq!(GlassSource::accent_of_wallpaper(&wall, display, display).0, blurred.accent());
        // A strip of the clear copy is as large as the part of the copy it lies on, and not held at a thousand pixels.
        let wide = clear.strip(PxRect::new(0, 0, 1001, 40), Material::Liquid);
        assert_eq!((wide.width, wide.height), (501, 20));
        let far = GlassSource { image: Image::filled(4000, 20, (1, 2, 3)), factor: 2.0, kind: Kind::Clear, accent: None, unread: None, around: None };
        assert_eq!(far.strip(PxRect::new(0, 0, 8000, 40), Material::Frosted).width, 4000, "no strip of the clear copy is shrunk to a thousand pixels");
        assert_eq!(GlassSource::plain((1, 2, 3)).strip(PxRect::new(0, 0, 5000, 8), Material::Frosted).width, 1024, "the soft copy is held at that");
    }

    #[test]
    fn liquid_glass_has_at_most_forty_thousand_pixels_in_the_shape_of_what_it_is_for_and_frosted_glass_is_as_it_was() {
        // A display of 1920 by 1200 and one of 3840 by 2160: the clear copy is half of each, the soft one an eighth.
        let displays = [(1920u32, 1200u32), (3840, 2160)];
        for (width, height) in displays {
            let made = |image, factor, kind| GlassSource { image, factor, kind, accent: None, unread: None, around: None };
            let clear = made(Image::filled(width / 2, height / 2, (9, 8, 7)), 2.0, Kind::Clear);
            let soft = made(Image::filled(width / 8, height / 8, (9, 8, 7)), 8.0, Kind::Blurred);
            // Surfaces of every kind, in physical pixels: a bar, a dock lying and upright, a menu, the hub, Search, Quick Preview, a whole display.
            let rects = [
                (width, 36 * 3 / 2),
                (width, 180),
                (180, height - 72),
                (260 * 3 / 2, 320 * 3 / 2),
                (404 * 3 / 2, 508 * 3 / 2),
                (736 * 3 / 2, 576 * 3 / 2),
                (width * 6 / 10, height * 6 / 10),
                (width * 9 / 10, height * 9 / 10),
                (width, height),
            ];
            for (rect_w, rect_h) in rects {
                let rect = PxRect::from_size(10, 10, rect_w as i32, rect_h as i32);
                for (name, copy) in [("clear", &clear), ("soft", &soft)] {
                    let liquid = copy.strip(rect, Material::Liquid);
                    let pixels = liquid.width * liquid.height;
                    assert!(pixels <= MOST_LIQUID_PIXELS, "{width}x{height} {name} copy, {rect_w}x{rect_h}: {pixels} pixels");
                    assert_eq!(liquid.bgra.len(), pixels as usize * 4);
                    // The shape of what it is for: the ratio of the sides is that of the rectangle to within a pixel's worth.
                    let (full_w, full_h) = (liquid.width.max(1) as f64, liquid.height.max(1) as f64);
                    let uncut = copy.strip(rect, Material::Frosted);
                    if uncut.width * uncut.height > MOST_LIQUID_PIXELS {
                        assert!(pixels > MOST_LIQUID_PIXELS * 9 / 10, "{name} {rect_w}x{rect_h}: shrunk more than it had to be ({pixels})");
                        let (a, b) = (full_w / full_h, f64::from(uncut.width) / f64::from(uncut.height));
                        assert!((a / b - 1.0).abs() < 0.1 + 2.0 / full_h.min(full_w), "{name} {rect_w}x{rect_h}: {a} against {b}");
                    } else {
                        assert_eq!((liquid.width, liquid.height), (uncut.width, uncut.height), "{name} {rect_w}x{rect_h}: small ones stay as they are");
                    }
                    // Frosted glass is not touched by the limit.
                    assert_eq!(uncut.width, ((rect_w as f64 / copy.factor).ceil() as u32).clamp(1, copy.kind.most()));
                }
            }
        }
        // The limit itself, for sizes of every shape: never over, never a side of nothing.
        for (width, height) in [(1, 1), (200, 200), (201, 200), (1500, 60), (16384, 3), (3, 16384), (16384, 16384), (999, 41), (40_000, 1)] {
            let (w, h) = within((width, height), MOST_LIQUID_PIXELS);
            assert!(w >= 1 && h >= 1 && w * h <= MOST_LIQUID_PIXELS, "{width}x{height} became {w}x{h}");
        }
        assert_eq!(within((200, 200), MOST_LIQUID_PIXELS), (200, 200));
        assert_eq!(within((1500, 60), MOST_LIQUID_PIXELS), (1000, 40));
    }

    #[test]
    fn the_clear_copy_is_cut_as_the_smooth_resample_does_it_to_within_a_level_and_exactly_where_it_lies_on_whole_pixels() {
        let copy = textured(300, 200);
        // Parts of every kind: whole pixels, half ones, and ones that reach beyond the copy on every side.
        let parts = [
            (0.0, 0.0, 300.0, 200.0, 300, 200),
            (10.0, 20.0, 100.0, 50.0, 100, 50),
            (10.5, 20.25, 100.0, 50.0, 100, 50),
            (12.7, 3.3, 101.5, 77.9, 102, 78),
            (-30.0, -10.0, 90.0, 60.0, 90, 60),
            (250.0, 150.0, 120.0, 90.0, 120, 90),
            (40.0, 40.0, 7.0, 5.0, 14, 10),
            (40.0, 40.0, 70.0, 50.0, 11, 9),
        ];
        for (x, y, w, h, out_w, out_h) in parts {
            let (fast, slow) = (cut_clear(&copy, (x, y, w, h), (out_w, out_h)), copy.sample(x, y, w, h, out_w, out_h));
            let worst = fast.bgra.iter().zip(&slow.bgra).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            assert!(worst <= 1, "the part {x}, {y}, {w}, {h} as {out_w} by {out_h}: {worst} levels from the smooth resample");
        }
        // Whole pixels: what is cut is the pixels that are there.
        let whole = cut_clear(&copy, (10.0, 20.0, 100.0, 50.0), (100, 50));
        for row in 0..50usize {
            assert!(whole.bgra[row * 400..(row + 1) * 400] == copy.bgra[((20 + row) * 300 + 10) * 4..((20 + row) * 300 + 110) * 4], "row {row}");
        }
        // Flat stays flat, whatever the part, and nothing to cut from is a picture of the size asked for and nothing in it.
        let flat = Image::filled(50, 40, (12, 34, 56));
        assert!(cut_clear(&flat, (3.3, 4.4, 20.2, 10.1), (21, 11)).bgra.chunks_exact(4).all(|pixel| pixel == [56, 34, 12, 255]));
        let none = cut_clear(&Image::new(0, 0), (0.0, 0.0, 10.0, 10.0), (5, 6));
        assert_eq!((none.width, none.height, none.bgra.len()), (5, 6, 120));
        assert_eq!(cut_clear(&Image::filled(1, 1, (1, 2, 3)), (-5.0, -5.0, 40.0, 40.0), (3, 3)).bgra[..4], [3, 2, 1, 255]);
    }

    #[test]
    fn a_picture_that_is_not_there_is_an_error_and_not_a_panic() {
        let _com = crate::com::ComGuard::multithreaded();
        assert!(Source::open(r"C:\no\such\picture.jpg", None).is_err());
        assert!(Source::open(r"C:\no\such\picture.jpg", Some((0, 0, 10, 10))).is_err());
    }

    #[test]
    fn a_wallpaper_that_cannot_be_read_leaves_the_colour_of_the_desktop_in_every_copy() {
        let _com = crate::com::ComGuard::multithreaded();
        let display = PxRect::new(0, 0, 400, 240);
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-wallpaper-broken", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let broken = dir.join("not-a-picture.jpg");
        std::fs::write(&broken, b"this is not a picture").unwrap();
        for path in [Some(broken.to_string_lossy().into_owned()), Some(r"C:\no\such\picture.jpg".to_owned()), None] {
            let wall = Wallpaper { path, position: Position::Fill, background: (30, 60, 90) };
            let (blurred, clear) = GlassSource::render_both(&wall, display, display);
            let flat = |amount| {
                let mut one = Image::filled(1, 1, (30, 60, 90));
                imaging::saturate(&mut one, amount);
                one.bgra
            };
            for (copy, amount) in [(&blurred, SATURATION), (&clear, CLEAR_SATURATION)] {
                assert!(copy.image.bgra.chunks_exact(4).all(|pixel| pixel == flat(amount)), "{:?}: the colour of the desktop, made more colourful", wall.path);
            }
            assert_eq!(blurred.accent(), Some((30, 60, 90)), "the colour of the desktop is a colour too");
            // A picture that is there and cannot be read says so, so that it is tried again. A desktop with no picture has nothing to try again.
            assert_eq!((blurred.unread().is_some(), clear.unread().is_some()), (wall.path.is_some(), wall.path.is_some()), "{:?}", wall.path);
        }
    }

    // Where a picture is read from ----------------------------------------------------------------------------

    const NAMED: &str = r"\\server\share\sea.jpg";
    const COPY: &str = r"C:\Users\me\AppData\Roaming\Microsoft\Windows\Themes\TranscodedWallpaper";

    /// What `read_from` says, and whether it had to look for Windows' copy to say it.
    fn read_from_asking(place: DriveClass, kept: Option<Kept>, copy: Option<&str>) -> (Option<String>, bool) {
        let asked = std::cell::Cell::new(false);
        let file = read_from(place, kept, NAMED, || {
            asked.set(true);
            copy.map(str::to_owned)
        });
        (file, asked.get())
    }

    #[test]
    fn a_file_on_this_computer_is_read_where_it_is_and_windows_copy_is_not_even_looked_for() {
        for copy in [Some(COPY), None] {
            assert_eq!(read_from_asking(DriveClass::Local, Some(Kept::Here), copy), (Some(NAMED.to_owned()), false), "{copy:?}");
        }
    }

    #[test]
    fn a_file_that_has_gone_is_read_from_the_copy_and_from_nothing_when_there_is_none() {
        assert_eq!(read_from_asking(DriveClass::Local, Some(Kept::Gone), Some(COPY)), (Some(COPY.to_owned()), true));
        assert_eq!(read_from_asking(DriveClass::Local, Some(Kept::Gone), None), (None, true));
    }

    #[test]
    fn a_file_that_is_kept_online_only_is_not_fetched_while_windows_has_a_copy() {
        assert_eq!(read_from_asking(DriveClass::Local, Some(Kept::Elsewhere), Some(COPY)), (Some(COPY.to_owned()), true));
        // Without a copy the file itself is all there is, and reading it makes Windows fetch it.
        assert_eq!(read_from_asking(DriveClass::Local, Some(Kept::Elsewhere), None), (Some(NAMED.to_owned()), true));
    }

    #[test]
    fn a_place_that_may_not_answer_is_not_asked_about_the_file_while_windows_has_a_copy() {
        for kept in [None, Some(Kept::Here), Some(Kept::Gone), Some(Kept::Elsewhere)] {
            assert_eq!(read_from_asking(DriveClass::MayNotAnswer, kept, Some(COPY)), (Some(COPY.to_owned()), true), "{kept:?}");
            // Without a copy there is nothing else to read, and whether the file is there is not known.
            assert_eq!(read_from_asking(DriveClass::MayNotAnswer, kept, None), (Some(NAMED.to_owned()), true), "{kept:?}");
        }
    }

    #[test]
    fn a_local_file_that_nobody_asked_about_is_read_where_it_is() {
        assert_eq!(read_from_asking(DriveClass::Local, None, Some(COPY)), (Some(NAMED.to_owned()), false));
    }

    #[test]
    fn what_a_file_on_this_computer_is_like_is_told_without_reading_it() {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-wallpaper-kept", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("sea.jpg");
        std::fs::write(&file, b"x").unwrap();
        assert_eq!(kept_of(&file.to_string_lossy()), Kept::Here);
        assert_eq!(kept_of(&dir.join("gone.jpg").to_string_lossy()), Kept::Gone);
        assert_eq!(kept_of(&dir.to_string_lossy()), Kept::Gone, "a folder is no picture");
    }

    #[test]
    fn a_picture_that_cannot_be_read_is_read_from_the_copy_that_windows_has_of_it() {
        let _com = crate::com::ComGuard::multithreaded();
        let display = PxRect::new(0, 0, 400, 240);
        let copy = picture_file("own-copy", 640, 400);
        let broken = {
            let path = std::path::Path::new(&copy).with_file_name("held.jpg");
            std::fs::write(&path, b"this is not a picture").unwrap();
            path.to_string_lossy().into_owned()
        };
        let wall = Wallpaper { path: Some(broken.clone()), position: Position::Fill, background: (30, 60, 90) };
        let is_flat = |canvas: &Image| canvas.bgra.chunks_exact(4).all(|pixel| pixel == [90, 60, 30, 255]);
        // No copy: the colour of the desktop, and it is said that the picture could not be read.
        let ([colour], unread) = paint_with(&wall, display, display, [SHRINK], |_| None);
        assert!(is_flat(&colour) && unread.is_some(), "no copy, no picture");
        // A copy: the picture, nothing unread, and Windows was asked about the picture that Explorer names.
        let asked = std::cell::RefCell::new(Vec::new());
        let ([drawn], unread) = paint_with(&wall, display, display, [SHRINK], |picture| {
            asked.borrow_mut().push(picture.to_owned());
            Some(copy.clone())
        });
        assert_eq!((unread, asked.take()), (None, vec![broken.clone()]));
        assert!(!is_flat(&drawn), "the copy was drawn");
        // A copy that cannot be read either, or that is the very file that failed, is the colour again, and the file is not tried twice.
        let ([colour], unread) = paint_with(&wall, display, display, [SHRINK], |_| Some(broken.clone()));
        assert!(is_flat(&colour) && unread.is_some());
        let ([colour, _], unread) = paint_with(&wall, display, display, [SHRINK, SHRINK * 2], |_| Some(r"C:\no\such\copy.jpg".to_owned()));
        assert!(is_flat(&colour) && unread.is_some());
        // A desktop with no picture has none to read and nothing to ask.
        let none = Wallpaper { path: None, ..wall };
        let ([colour], unread) = paint_with(&none, display, display, [SHRINK], |_| panic!("there is no picture"));
        assert!(is_flat(&colour) && unread.is_none());
    }

    #[test]
    fn the_colour_for_the_accent_says_too_when_the_picture_could_not_be_read() {
        let _com = crate::com::ComGuard::multithreaded();
        let display = PxRect::new(0, 0, 400, 240);
        let wall = Wallpaper { path: Some(r"C:\no\such\picture.jpg".to_owned()), position: Position::Fill, background: (30, 90, 200) };
        let (colour, unread) = GlassSource::accent_of_wallpaper(&wall, display, display);
        assert_eq!(colour, Some((30, 90, 200)));
        assert!(unread.is_some());
        assert_eq!(GlassSource::accent_of_wallpaper(&Wallpaper { path: None, ..wall }, display, display).1, None);
    }

    // The colour of a picture --------------------------------------------------------------------------------

    /// A picture of `width` by `height` whose pixels are `colour(x, y)`.
    fn made(width: u32, height: u32, colour: impl Fn(u32, u32) -> (u8, u8, u8)) -> Image {
        let mut image = Image::new(width, height);
        for y in 0..height {
            for x in 0..width {
                let (r, g, b) = colour(x, y);
                let at = ((y * width + x) * 4) as usize;
                image.bgra[at..at + 4].copy_from_slice(&[b, g, r, 255]);
            }
        }
        image
    }

    #[test]
    fn a_grey_picture_has_no_colour_and_half_a_red_one_is_red() {
        assert_eq!(accent_of(&made(40, 30, |x, _| (x as u8 * 6, x as u8 * 6, x as u8 * 6))), None, "every grey");
        assert_eq!(accent_of(&made(40, 30, |_, _| (120, 124, 118))), None, "a grey with a cast is none");
        assert_eq!(accent_of(&Image::new(0, 0)), None, "nothing at all");
        assert_eq!(accent_of(&made(40, 30, |x, _| if x < 20 { (255, 0, 0) } else { (128, 128, 128) })), Some((255, 0, 0)));
        // Only the very dark and the very light: black and white have no hue to take, and a faint tint of them is not one either.
        assert_eq!(accent_of(&made(40, 30, |x, _| if x < 20 { (4, 0, 0) } else { (255, 250, 250) })), None);
    }

    #[test]
    fn a_blue_sky_over_a_brown_ground_is_blue() {
        let sky_over_ground = |y_sky: u32| made(60, 40, move |_, y| if y < y_sky { (70, 130, 225) } else { (120, 85, 50) });
        // The sky has more colour in it than the ground, so it wins even where the ground is a good deal larger.
        assert_eq!(accent_of(&sky_over_ground(20)), Some((70, 130, 225)));
        assert_eq!(accent_of(&sky_over_ground(14)), Some((70, 130, 225)));
        // Where there is hardly any sky at all it is the ground.
        assert_eq!(accent_of(&sky_over_ground(3)), Some((120, 85, 50)));
    }

    #[test]
    fn one_hue_is_not_cut_in_two_where_the_circle_closes_and_the_colour_is_the_mean_of_the_hue() {
        // Reds on both sides of 0 degrees, one a little towards orange and one a little towards pink: one hue, and the mean of the two.
        let red = made(40, 30, |x, _| if x % 2 == 0 { (230, 20, 0) } else { (230, 0, 20) });
        assert_eq!(accent_of(&red), Some((230, 10, 10)));
        // Many shades of one hue (green here) are together stronger than one single stronger colour of another.
        let shades = made(60, 30, |x, _| if x < 10 { (0, 0, 255) } else { (0, 100 + x as u8, 20) });
        assert_eq!(accent_of(&shades).map(|(r, _, b)| (r, b)), Some((0, 20)));
    }

    #[test]
    fn a_deep_colour_of_any_hue_is_a_colour_and_black_is_not() {
        // Blue, violet and green are dark by luma and strong by their own channel: they count.
        for (colour, what) in [((0, 0, 170), "a deep blue desktop"), ((8, 22, 70), "navy"), ((0, 40, 12), "dark green"), ((40, 8, 70), "dark purple")] {
            let found = accent_of(&made(40, 30, |_, _| colour));
            assert_eq!(found, Some(colour), "{what}");
        }
        // What is nearly black in every channel is not, however much of the little there is the strongest.
        assert_eq!(accent_of(&made(40, 30, |_, _| (0, 0, 27))), None);
        assert_eq!(accent_of(&made(40, 30, |_, _| (27, 6, 0))), None);
    }

    #[test]
    fn a_hue_that_lies_on_the_edge_of_two_bins_is_not_beaten_by_a_weaker_colour() {
        // Orange-red whose hues run from 2 to 13 degrees (the edge of two bins is at 7.5) over a good part of the picture, and a blue of less.
        // Hue h of full value: (255, 255 * h / 60, 0) for h under 60.
        let orange = |at: u32| {
            let degrees = 2.0 + 11.0 * f64::from(at % 12) / 11.0;
            (255u8, (255.0 * degrees / 60.0).round() as u8, 0u8)
        };
        let picture = made(100, 20, |x, _| if x < 45 { orange(x) } else if x < 85 { (40, 120, 220) } else { (110, 110, 110) });
        let (r, g, b) = accent_of(&picture).expect("a colour");
        assert!(r > 240 && g < 70 && b < 5, "the orange-red wins: {r},{g},{b}");
    }

    #[test]
    fn the_colour_of_a_picture_is_the_colour_before_it_is_blurred() {
        let _com = crate::com::ComGuard::multithreaded();
        let display = PxRect::new(0, 0, 640, 400);
        let canvas = made(80, 50, |x, _| if x < 40 { (30, 90, 200) } else { (200, 60, 40) });
        let before = accent_of(&canvas);
        let copy = GlassSource::blurred(canvas);
        assert_eq!(copy.accent(), before, "the copy has the colour it was found as, before the blur mixed the two halves");
        let blurred = accent_of(&copy.image);
        assert_ne!(blurred, before, "after the blur it is a different colour: the test would prove nothing otherwise");
        let colour = Wallpaper { path: None, position: Position::Fill, background: (0, 0, 0) };
        assert!(GlassSource::plain((9, 9, 9)).accent().is_none() && GlassSource::accent_of_wallpaper(&colour, display, display).0.is_none());
    }

    #[test]
    fn strip_of_a_plain_source_is_that_colour() {
        let glass = GlassSource::plain((10, 20, 30));
        let strip = glass.strip(PxRect::new(0, 0, 3, 2), Material::Frosted);
        assert_eq!(&strip.bgra[0..4], &[30, 20, 10, 255]);
        assert!(glass.brightness(PxRect::new(0, 0, 4, 4)) < 0.1);
    }
}
