//! App icons as PNG, taken from the shell the same way File Explorer does.
//!
//! Windows icons come with very different amounts of empty space around the drawing. Left alone
//! they look ragged in a row, so each icon is trimmed and re-centred to fill the same share of its
//! square, or, for an app when the person wants it (`AppIcons::Shape`), put on a tile of one shape (`tiles.rs`).
//! Call from a worker thread with COM initialised: the shell can take a while.

use std::ffi::c_void;
use std::mem::size_of;

use windows::Win32::Foundation::{E_FAIL, SIZE};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits,
    GetObjectW, HBITMAP, HGDIOBJ,
};
use windows::Win32::Graphics::Imaging::GUID_WICPixelFormat32bppPBGRA;
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::System::Com::IBindCtx;
use windows::Win32::UI::Controls::{ILD_TRANSPARENT, IImageList};
use windows::Win32::UI::Shell::{
    IShellItem, IShellItemImageFactory, SHCreateItemFromParsingName, SHFILEINFOW, SHGFI_ICON, SHGFI_LARGEICON, SHGFI_SYSICONINDEX,
    SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SHGetImageList, SHIL_EXTRALARGE, SHIL_JUMBO, SIIGBF, SIIGBF_ICONONLY, SIIGBF_THUMBNAILONLY,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, HICON};
use windows::core::{Error, HSTRING, Interface, Result};

use crate::apps::apps_folder_path;
use crate::imaging::{self, Format, Image};
use crate::model::AppIcons;
use crate::tiles;

/// The size asked of the shell. Large enough for a magnified dock on a dense display.
const SOURCE_SIZE: u32 = 256;
/// Share of the square that the drawing fills after trimming, and that a tile fills.
pub(crate) const FILL: f64 = 0.9;

/// The icon of an app as PNG bytes, `size` pixels square.
/// Tries the installed-apps entry first, then the program file.
pub fn app_icon(aumid: Option<&str>, exe: Option<&str>, size: u32) -> Option<Vec<u8>> {
    app_icon_as(aumid, exe, size, AppIcons::Plain)
}

/// `app_icon`, drawn as `look` says: on a tile of one shape, or as Windows gives it.
pub fn app_icon_as(aumid: Option<&str>, exe: Option<&str>, size: u32, look: AppIcons) -> Option<Vec<u8>> {
    let from_app = aumid.and_then(|a| picture_png(&apps_folder_path(a), size, look).ok());
    from_app.or_else(|| exe.and_then(|e| picture_png(e, size, look).ok()))
}

/// The icon of anything the shell can name: a file, a folder, `shell:` addresses.
pub fn item_icon(parsing_name: &str, size: u32) -> Result<Vec<u8>> {
    picture_png(parsing_name, size, AppIcons::Plain)
}

/// What the shell gives for `parsing_name`, drawn as `look` says, as PNG bytes.
fn picture_png(parsing_name: &str, size: u32, look: AppIcons) -> Result<Vec<u8>> {
    render(&shell_picture(parsing_name, SOURCE_SIZE, SIIGBF_ICONONLY)?, size, look)
}

/// A picture from the shell as PNG bytes: trimmed to fill its square, or put on a tile.
fn render(raw: &Image, size: u32, look: AppIcons) -> Result<Vec<u8>> {
    let size = size.clamp(16, 512);
    let image = match look {
        AppIcons::Plain => fit(raw, size)?,
        AppIcons::Shape => tiles::on_tile(raw, size)?,
    };
    imaging::encode(&image, false, Format::Png)
}

/// What a file looks like: its contents in small where Windows can draw them, in their own shape, or else its icon. At most `size`
/// pixels either way, as PNG bytes. Windows keeps such pictures, and makes one that it does not have yet by reading the file.
pub fn file_picture(path: &str, size: u32) -> Option<Vec<u8>> {
    let contents = shell_picture(path, size.clamp(16, 512), SIIGBF_THUMBNAILONLY).and_then(|image| imaging::encode(&image, true, Format::Png));
    contents.or_else(|_| item_icon(path, size)).ok()
}

/// The picture Windows gives a kind of file, from its extension alone: `Some("txt")` for a text file,
/// `Some("")` for a file with no extension, `None` for a folder. `size` pixels square, straight alpha.
///
/// The shell is asked about a made-up name with the attribute of the kind, and told not to open
/// anything: no file by that name is looked for, so no file of anyone's is touched. The type's own
/// icon may still live in a file of a reader that is installed on a place that does not answer, so
/// callers wait for this only on a thread that nobody waits for beyond a short while.
/// Call from a worker thread with COM initialised.
pub fn type_icon(ext: Option<&str>, size: u32) -> Option<Image> {
    let size = size.clamp(16, 512);
    let (name, attributes) = made_up_name(ext);
    let from_list = system_icon_index(&name, attributes).and_then(|index| {
        // The picture of the largest list first when the page wants something large; a type with
        // no large picture of its own comes out of it as the small one in a corner, and is then
        // taken from the smaller list instead.
        let large = if size > 48 { list_icon(index, SHIL_JUMBO).filter(|raw| !is_corner_only(raw)) } else { None };
        large.or_else(|| list_icon(index, SHIL_EXTRALARGE).filter(has_content))
    });
    let raw = from_list.or_else(|| large_icon(&name, attributes))?;
    fit(&raw, size).ok()
}

/// `type_icon` as PNG bytes.
pub fn type_icon_png(ext: Option<&str>, size: u32) -> Option<Vec<u8>> {
    imaging::encode(&type_icon(ext, size)?, false, Format::Png).ok()
}

/// The longest extension asked for.
const MOST_EXT_LEN: usize = 20;

/// The extension as far as it is one: up to 20 letters, digits and `_ + -`. Anything else is no
/// extension, so that a made-up name can never hold a separator, a dot or a wildcard.
fn clean_ext(ext: &str) -> &str {
    let fine = ext.len() <= MOST_EXT_LEN && ext.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '+' | '-'));
    if fine { ext } else { "" }
}

/// The name and attribute that the shell is asked about: `x` that is a directory, or `x.<ext>` (`x.`
/// when there is no extension) that is an ordinary file.
fn made_up_name(ext: Option<&str>) -> (String, FILE_FLAGS_AND_ATTRIBUTES) {
    match ext {
        None => ("x".to_owned(), FILE_ATTRIBUTE_DIRECTORY),
        Some(ext) => (format!("x.{}", clean_ext(ext)), FILE_ATTRIBUTE_NORMAL),
    }
}

/// An icon handle that is destroyed when this goes away, however the code that holds it ends.
struct OwnedIcon(HICON);

impl Drop for OwnedIcon {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            // SAFETY: the handle came from the shell as an icon we own (a copy made for us), and
            // nothing else destroys it.
            let _ = unsafe { DestroyIcon(self.0) };
        }
    }
}

/// The index of the kind's picture in the system image list. `USEFILEATTRIBUTES` makes the shell take
/// the attribute for the file and not look for the file.
fn system_icon_index(name: &str, attributes: FILE_FLAGS_AND_ATTRIBUTES) -> Option<i32> {
    let wide = HSTRING::from(name);
    let mut info = SHFILEINFOW::default();
    // SAFETY: `wide` is a valid wide string that lives past the call; `info` is a zeroed structure of
    // the size given. No icon handle is asked for, so there is nothing to free.
    let list = unsafe {
        SHGetFileInfoW(&wide, attributes, Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_USEFILEATTRIBUTES | SHGFI_SYSICONINDEX)
    };
    (list != 0).then_some(info.iIcon)
}

/// The picture at `index` of one of the system's image lists (`SHIL_JUMBO`: 256 px, `SHIL_EXTRALARGE`:
/// 48 px at 100 % scale), drawn with its transparency. Its size is whatever the list made, read
/// from the picture itself.
fn list_icon(index: i32, which: u32) -> Option<Image> {
    // SAFETY: COM calls with valid arguments on this thread, which has COM initialised. The system
    // image list itself is not ours to free; the icon made from it is, and `OwnedIcon` destroys it.
    unsafe {
        let list: IImageList = SHGetImageList(which as i32).ok()?;
        let icon = OwnedIcon(list.GetIcon(index, ILD_TRANSPARENT.0).ok()?);
        if icon.0.is_invalid() {
            return None;
        }
        imaging::image_from_icon(icon.0).ok()
    }
}

/// The last resort: the large icon the shell hands out for the kind, as a handle of our own.
fn large_icon(name: &str, attributes: FILE_FLAGS_AND_ATTRIBUTES) -> Option<Image> {
    let wide = HSTRING::from(name);
    let mut info = SHFILEINFOW::default();
    // SAFETY: as in `system_icon_index`; this time the shell hands back an icon handle, which the
    // owner type destroys whatever happens next.
    let icon = unsafe {
        let found = SHGetFileInfoW(&wide, attributes, Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON | SHGFI_USEFILEATTRIBUTES);
        OwnedIcon(if found != 0 { info.hIcon } else { HICON::default() })
    };
    if icon.0.is_invalid() {
        return None;
    }
    imaging::image_from_icon(icon.0).ok().filter(has_content)
}

/// Whether anything of the picture can be seen.
fn has_content(image: &Image) -> bool {
    content_bounds(image).is_some()
}

/// Pure: whether everything that can be seen lies in the top-left quarter of a `width` x `height`
/// picture, or nothing can be seen at all.
fn in_top_left_quarter(bounds: Option<(u32, u32, u32, u32)>, width: u32, height: u32) -> bool {
    match bounds {
        None => true,
        Some((_, _, right, bottom)) => right <= width / 2 && bottom <= height / 2,
    }
}

/// A type with no large picture gets its 48 px one drawn into a corner of the 256 px canvas.
fn is_corner_only(image: &Image) -> bool {
    in_top_left_quarter(content_bounds(image), image.width, image.height)
}

/// Asks the shell for a picture of an item, the kind that `which` says. The pixels come back with colour multiplied by alpha.
pub(crate) fn shell_picture(parsing_name: &str, size: u32, which: SIIGBF) -> Result<Image> {
    // SAFETY: COM calls with valid arguments; the bitmap is deleted before returning.
    unsafe {
        let item: IShellItem = SHCreateItemFromParsingName(&HSTRING::from(parsing_name), None::<&IBindCtx>)?;
        let factory: IShellItemImageFactory = item.cast()?;
        let bitmap = factory.GetImage(SIZE { cx: size as i32, cy: size as i32 }, which)?;
        let image = read_bitmap(bitmap);
        let _ = DeleteObject(HGDIOBJ(bitmap.0));
        image
    }
}

/// Copies a GDI bitmap into memory, rows from the top.
///
/// # Safety
/// `bitmap` must be a live bitmap handle.
unsafe fn read_bitmap(bitmap: HBITMAP) -> Result<Image> {
    // SAFETY: the structures are zero-initialised and correctly sized; the pixel buffer holds
    // width x height x 4 bytes, which is what a 32-bit request writes.
    unsafe {
        let mut info = BITMAP::default();
        if GetObjectW(HGDIOBJ(bitmap.0), size_of::<BITMAP>() as i32, Some(&mut info as *mut BITMAP as *mut c_void)) == 0 {
            return Err(Error::from(E_FAIL));
        }
        let (width, height) = (info.bmWidth.max(0) as u32, info.bmHeight.unsigned_abs());
        if width == 0 || height == 0 {
            return Err(Error::from(E_FAIL));
        }
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: width as i32,
                // A negative height asks for rows from the top.
                biHeight: -(height as i32),
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut image = Image::new(width, height);
        let dc = CreateCompatibleDC(None);
        let lines = GetDIBits(dc, bitmap, 0, height, Some(image.bgra.as_mut_ptr() as *mut c_void), &mut header, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        if lines == 0 {
            return Err(Error::from(E_FAIL));
        }
        // Old icons have no alpha channel at all and read back as fully transparent.
        if image.bgra.chunks_exact(4).all(|p| p[3] == 0) {
            for p in image.bgra.chunks_exact_mut(4) {
                p[3] = 255;
            }
        }
        Ok(image)
    }
}

/// The smallest rectangle that holds every pixel that is not (nearly) transparent:
/// (left, top, right, bottom), far edges exclusive. `None` for an empty image.
pub(crate) fn content_bounds(image: &Image) -> Option<(u32, u32, u32, u32)> {
    let (mut left, mut top, mut right, mut bottom) = (image.width, image.height, 0u32, 0u32);
    for y in 0..image.height {
        let row = &image.bgra[(y * image.width * 4) as usize..((y + 1) * image.width * 4) as usize];
        for (x, p) in row.chunks_exact(4).enumerate() {
            if p[3] > 12 {
                let x = x as u32;
                left = left.min(x);
                right = right.max(x + 1);
                top = top.min(y);
                bottom = bottom.max(y + 1);
            }
        }
    }
    (right > left && bottom > top).then_some((left, top, right, bottom))
}

/// The square part of the source to keep so that the drawing fills `FILL` of the result:
/// (x, y, side). The square is centred on the drawing and kept inside the image.
pub(crate) fn crop_square(width: u32, height: u32, bounds: (u32, u32, u32, u32)) -> (u32, u32, u32) {
    let (left, top, right, bottom) = bounds;
    let content = (right - left).max(bottom - top) as f64;
    let limit = width.min(height);
    let side = ((content / FILL).ceil() as u32).clamp(1, limit);
    let centre_x = (left + right) as f64 / 2.0;
    let centre_y = (top + bottom) as f64 / 2.0;
    let x = (centre_x - side as f64 / 2.0).round().clamp(0.0, (width - side) as f64) as u32;
    let y = (centre_y - side as f64 / 2.0).round().clamp(0.0, (height - side) as f64) as u32;
    (x, y, side)
}

/// Corner radius given to a full-square icon, and to a tile, as a share of its side.
pub(crate) const CORNER: f64 = 0.225;

/// True when the drawing is an opaque square right into its corners: a picture with no shape of
/// its own, which looks out of place beside icons that have one.
pub(crate) fn is_full_square(image: &Image, bounds: (u32, u32, u32, u32)) -> bool {
    let (left, top, right, bottom) = bounds;
    let (width, height) = (right - left, bottom - top);
    if width.abs_diff(height) > width.max(height) / 20 {
        return false;
    }
    let opaque = |x: u32, y: u32| image.bgra[((y * image.width + x) * 4 + 3) as usize] >= 250;
    opaque(left, top) && opaque(right - 1, top) && opaque(left, bottom - 1) && opaque(right - 1, bottom - 1)
}

/// Rounds the corners of the square at (`x`, `y`) with side `side`, smoothing the edge.
/// Works on straight or premultiplied pixels alike, since every channel is scaled.
pub(crate) fn round_corners(image: &mut Image, x: f64, y: f64, side: f64, radius: f64) {
    let reach = radius.ceil() as i64 + 1;
    let (x0, y0, x1, y1) = (x.floor() as i64, y.floor() as i64, (x + side).ceil() as i64, (y + side).ceil() as i64);
    for py in y0.max(0)..y1.min(i64::from(image.height)) {
        for px in x0.max(0)..x1.min(i64::from(image.width)) {
            // Only the four corner squares can be affected.
            let near_x = px < x0 + reach || px >= x1 - reach;
            let near_y = py < y0 + reach || py >= y1 - reach;
            if !(near_x && near_y) {
                continue;
            }
            let (cx, cy) = (px as f64 + 0.5, py as f64 + 0.5);
            // Distance outside the nearest corner's circle; inside it, nothing changes.
            let dx = (x + radius - cx).max(cx - (x + side - radius)).max(0.0);
            let dy = (y + radius - cy).max(cy - (y + side - radius)).max(0.0);
            let cover = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            if cover < 1.0 {
                let i = ((py as u32 * image.width + px as u32) * 4) as usize;
                for channel in &mut image.bgra[i..i + 4] {
                    *channel = (f64::from(*channel) * cover).round() as u8;
                }
            }
        }
    }
}

/// Where the drawing is in a picture of which Windows has only a small one: it gives that in the middle of a thin soft frame, which is as large as
/// what was asked for. `None` for any other picture. The frame is told by being there, faint, along each side, with nothing at all inside it.
fn in_frame(image: &Image) -> Option<(u32, u32, u32, u32)> {
    const DEPTH: u32 = 8;
    let (width, height) = (image.width, image.height);
    if width.min(height) < 8 * DEPTH {
        return None;
    }
    let alpha = |x: u32, y: u32| image.bgra[((y * width + x) * 4 + 3) as usize];
    let faint = |x: u32, y: u32| (13..=100).contains(&alpha(x, y));
    // The middle half of each side, since the frame has corners of its own.
    let framed = (width / 4..width * 3 / 4).all(|x| faint(x, 0) && faint(x, height - 1))
        && (height / 4..height * 3 / 4).all(|y| faint(0, y) && faint(width - 1, y));
    let (right, bottom) = (width - 1 - DEPTH, height - 1 - DEPTH);
    let empty = |x: u32, y: u32| alpha(x, y) <= 12;
    let apart = (DEPTH..=right).all(|x| empty(x, DEPTH) && empty(x, bottom)) && (DEPTH..=bottom).all(|y| empty(DEPTH, y) && empty(right, y));
    if framed && apart { tiles::bounds_over(image, 12, (DEPTH, DEPTH, right + 1, bottom + 1)) } else { None }
}

/// Trims the empty border and scales to `size`. Returns pixels with straight alpha.
fn fit(raw: &Image, size: u32) -> Result<Image> {
    let bounds = in_frame(raw).or_else(|| content_bounds(raw)).unwrap_or((0, 0, raw.width, raw.height));
    let (x, y, side) = crop_square(raw.width, raw.height, bounds);
    if is_full_square(raw, bounds) {
        // Shape it before scaling, while the pixels are still premultiplied, so the edge stays clean.
        let mut shaped = Image { width: raw.width, height: raw.height, bgra: raw.bgra.clone() };
        let content = f64::from((bounds.2 - bounds.0).min(bounds.3 - bounds.1));
        round_corners(&mut shaped, f64::from(bounds.0), f64::from(bounds.1), content, content * CORNER);
        return scale_square(&shaped, x, y, side, size);
    }
    scale_square(raw, x, y, side, size)
}

/// Scales the square at (`x`, `y`) with side `side` to `size` pixels.
pub(crate) fn scale_square(raw: &Image, x: u32, y: u32, side: u32, size: u32) -> Result<Image> {
    let factory = imaging::factory()?;
    // SAFETY: the buffer holds width x height x 4 bytes and outlives the calls that read it.
    unsafe {
        let bitmap = factory.CreateBitmapFromMemory(raw.width, raw.height, &GUID_WICPixelFormat32bppPBGRA, raw.width * 4, &raw.bgra)?;
        let clipper = factory.CreateBitmapClipper()?;
        clipper.Initialize(
            &bitmap,
            &windows::Win32::Graphics::Imaging::WICRect { X: x as i32, Y: y as i32, Width: side as i32, Height: side as i32 },
        )?;
        // Scaling happens on premultiplied pixels, which avoids dark fringes; the converter
        // inside scale_source then produces straight alpha for the PNG.
        imaging::scale_source(&factory, &clipper.cast()?, size, size)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with_block(width: u32, height: u32, block: (u32, u32, u32, u32)) -> Image {
        let mut image = Image::new(width, height);
        for y in block.1..block.3 {
            for x in block.0..block.2 {
                let i = ((y * width + x) * 4) as usize;
                image.bgra[i..i + 4].copy_from_slice(&[200, 200, 200, 255]);
            }
        }
        image
    }

    #[test]
    fn only_opaque_squares_count_as_full_squares() {
        let square = with_block(64, 64, (8, 8, 56, 56));
        assert!(is_full_square(&square, (8, 8, 56, 56)));
        let wide = with_block(64, 64, (0, 20, 64, 44));
        assert!(!is_full_square(&wide, (0, 20, 64, 44)));
        // A round drawing has empty corners inside its bounds.
        let mut disc = with_block(64, 64, (8, 8, 56, 56));
        for (x, y) in [(8, 8), (55, 8), (8, 55), (55, 55)] {
            disc.bgra[((y * 64 + x) * 4 + 3) as usize] = 0;
        }
        assert!(!is_full_square(&disc, (8, 8, 56, 56)));
    }

    #[test]
    fn rounding_clears_the_corners_and_nothing_else() {
        let mut image = with_block(64, 64, (0, 0, 64, 64));
        round_corners(&mut image, 0.0, 0.0, 64.0, 14.0);
        let alpha = |x: u32, y: u32| image.bgra[((y * 64 + x) * 4 + 3) as usize];
        assert_eq!([alpha(0, 0), alpha(63, 0), alpha(0, 63), alpha(63, 63)], [0, 0, 0, 0]);
        assert_eq!([alpha(32, 0), alpha(0, 32), alpha(32, 32), alpha(14, 14)], [255, 255, 255, 255]);
        // The edge of the curve is smoothed, not stepped.
        assert!((1..255).contains(&alpha(4, 4)) || (1..255).contains(&alpha(3, 5)) || (1..255).contains(&alpha(5, 3)));
    }

    #[test]
    fn content_bounds_finds_the_drawing() {
        let image = with_block(64, 64, (10, 20, 30, 50));
        assert_eq!(content_bounds(&image), Some((10, 20, 30, 50)));
        assert_eq!(content_bounds(&Image::new(8, 8)), None);
    }

    #[test]
    fn nearly_transparent_pixels_do_not_count() {
        let mut image = with_block(32, 32, (8, 8, 24, 24));
        image.bgra[3] = 6; // a faint speck in the corner
        assert_eq!(content_bounds(&image), Some((8, 8, 24, 24)));
    }

    #[test]
    fn crop_square_centres_the_drawing_and_leaves_a_margin() {
        // A 90 px drawing in the middle of 256: the square is 100 px, centred.
        let (x, y, side) = crop_square(256, 256, (83, 83, 173, 173));
        assert_eq!(side, 100);
        assert_eq!((x, y), (78, 78));
    }

    #[test]
    fn a_kind_of_file_is_asked_about_by_a_made_up_name() {
        assert_eq!(made_up_name(Some("txt")), ("x.txt".to_owned(), FILE_ATTRIBUTE_NORMAL));
        assert_eq!(made_up_name(Some("")), ("x.".to_owned(), FILE_ATTRIBUTE_NORMAL));
        assert_eq!(made_up_name(None), ("x".to_owned(), FILE_ATTRIBUTE_DIRECTORY));
        assert_eq!(made_up_name(Some("c++")).0, "x.c++");
        assert_eq!(made_up_name(Some("7z")).0, "x.7z");
        assert_eq!(made_up_name(Some("tar-gz_1")).0, "x.tar-gz_1");
    }

    #[test]
    fn an_extension_that_is_not_one_is_no_extension() {
        // Nothing that could make the made-up name a path, a wildcard or a second extension.
        for odd in ["%%%", "a.b", r"..\x", "a/b", "a b", "*", "a?", "日本", "x\0", "has:colon", "ab\\", "012345678901234567890"] {
            assert_eq!(clean_ext(odd), "", "{odd:?}");
            assert_eq!(made_up_name(Some(odd)).0, "x.", "{odd:?}");
        }
        // Twenty characters is the most; capitals are kept, since Windows reads them alike.
        assert_eq!(clean_ext("01234567890123456789"), "01234567890123456789");
        assert_eq!(clean_ext("PDF"), "PDF");
    }

    #[test]
    fn a_small_picture_in_a_corner_of_a_large_canvas_is_found_out() {
        // The 48 px picture of a type with no large one, drawn into the corner of 256.
        let corner = with_block(256, 256, (0, 0, 48, 48));
        assert!(is_corner_only(&corner));
        // A picture that reaches past the quarter is a real large one.
        assert!(!is_corner_only(&with_block(256, 256, (20, 20, 236, 236))));
        assert!(!is_corner_only(&with_block(256, 256, (0, 0, 129, 128))));
        assert!(is_corner_only(&with_block(256, 256, (10, 10, 128, 128))));
        // Nothing to see at all is not a picture either.
        assert!(is_corner_only(&Image::new(256, 256)));
        assert!(!has_content(&Image::new(8, 8)) && has_content(&with_block(8, 8, (1, 1, 3, 3))));
        assert!(in_top_left_quarter(None, 4, 4));
        assert!(in_top_left_quarter(Some((0, 0, 2, 2)), 4, 4) && !in_top_left_quarter(Some((0, 0, 3, 2)), 4, 4));
    }

    /// What the shell gives for a program that has only a small picture: that in the middle of a faint frame. The numbers are Windows' own.
    fn small_in_its_frame() -> Image {
        let mut image = Image::new(256, 256);
        for y in 0..256u32 {
            for x in 0..256u32 {
                let at = ((y * 256 + x) * 4) as usize;
                let depth = x.min(y).min(255 - x).min(255 - y);
                let (light, alpha) = [(0, 38), (0, 38), (255, 77), (255, 51), (255, 26)].get(depth as usize).copied().unwrap_or((0, 0));
                image.bgra[at..at + 4].copy_from_slice(&[light, light, light, alpha]);
                if (104..152).contains(&x) && (107..151).contains(&y) {
                    image.bgra[at..at + 4].copy_from_slice(&[30, 30, 200, 255]);
                }
            }
        }
        image
    }

    #[test]
    fn a_small_picture_is_taken_out_of_the_frame_that_windows_puts_round_it() {
        assert_eq!(in_frame(&small_in_its_frame()), Some((104, 107, 152, 151)));
        let _com = crate::com::ComGuard::multithreaded();
        let image = fit(&small_in_its_frame(), 100).unwrap();
        let alpha = |x: u32, y: u32| image.bgra[((y * 100 + x) * 4 + 3) as usize];
        // It fills its square as any other picture does, and nothing of the frame is left.
        assert_eq!([alpha(10, 50), alpha(89, 50)], [255, 255]);
        assert_eq!([alpha(0, 0), alpha(0, 50), alpha(99, 50), alpha(50, 99)], [0; 4]);
    }

    #[test]
    fn a_line_or_a_glow_of_a_picture_of_its_own_is_no_frame() {
        let change = |of: &dyn Fn(u32, u32, u8) -> u8| {
            let mut image = small_in_its_frame();
            for y in 0..256u32 {
                for x in 0..256u32 {
                    let at = ((y * 256 + x) * 4 + 3) as usize;
                    image.bgra[at] = of(x, y, image.bgra[at]);
                }
            }
            image
        };
        let depth = |x: u32, y: u32| x.min(y).min(255 - x).min(255 - y);
        for (what, image) in [
            ("a line that can be seen well", change(&|x, y, a| if depth(x, y) < 5 { 255 } else { a })),
            ("a glow that fills the picture", change(&|_, _, a| a.max(30))),
            ("a frame that is open at one side", change(&|x, y, a| if y > 250 && depth(x, y) < 5 { 0 } else { a })),
            ("a drawing that touches the frame", change(&|x, y, a| if (100..110).contains(&y) && x < 120 { 255 } else { a })),
            ("a drawing without a frame", change(&|x, y, a| if depth(x, y) < 5 { 0 } else { a })),
            ("nothing in the frame", change(&|x, y, a| if depth(x, y) < 5 { a } else { 0 })),
        ] {
            assert_eq!(in_frame(&image), None, "{what}");
        }
        assert_eq!(in_frame(&Image::new(48, 48)), None);
        assert_eq!(in_frame(&Image::filled(256, 256, (9, 9, 9))), None);
    }

    /// `fit` as version 0.2.0 had it, with its number for the corners. How much of its square a picture fills is held by the numbers in the tests of
    /// `crop_square`, which both use.
    fn fit_of_0_2_0(raw: &Image, size: u32) -> Result<Image> {
        let bounds = content_bounds(raw).unwrap_or((0, 0, raw.width, raw.height));
        let (x, y, side) = crop_square(raw.width, raw.height, bounds);
        if is_full_square(raw, bounds) {
            let mut shaped = Image { width: raw.width, height: raw.height, bgra: raw.bgra.clone() };
            let content = f64::from((bounds.2 - bounds.0).min(bounds.3 - bounds.1));
            round_corners(&mut shaped, f64::from(bounds.0), f64::from(bounds.1), content, content * 0.225);
            return scale_square(&shaped, x, y, side, size);
        }
        scale_square(raw, x, y, side, size)
    }

    #[test]
    fn as_they_are_is_what_version_0_2_0_gave_to_the_byte() {
        let _com = crate::com::ComGuard::multithreaded();
        let mut disc = with_block(256, 256, (20, 20, 236, 236));
        round_corners(&mut disc, 20.0, 20.0, 216.0, 108.0);
        let pictures = [
            with_block(256, 256, (0, 0, 256, 256)),
            with_block(256, 256, (30, 30, 226, 226)),
            with_block(256, 256, (10, 70, 250, 190)),
            with_block(256, 256, (100, 20, 160, 240)),
            disc,
            Image::new(256, 256),
        ];
        for (n, raw) in pictures.iter().enumerate() {
            for size in [8, 16, 48, 64, 130, 256, 600] {
                let then = fit_of_0_2_0(raw, size.clamp(16, 512)).and_then(|image| imaging::encode(&image, false, Format::Png));
                let now = render(raw, size, AppIcons::Plain);
                assert_eq!(now.ok(), then.ok(), "picture {n} at {size}");
            }
        }
    }

    #[test]
    fn the_look_that_is_one_shape_gives_another_picture_and_fails_for_a_picture_with_nothing_in_it() {
        let _com = crate::com::ComGuard::multithreaded();
        let raw = with_block(256, 256, (60, 60, 196, 196));
        assert_ne!(render(&raw, 64, AppIcons::Shape).unwrap(), render(&raw, 64, AppIcons::Plain).unwrap());
        assert!(render(&Image::new(256, 256), 64, AppIcons::Shape).is_err());
    }

    // Live: asks the shell on this machine; it reads no file of anyone's and never the network ------------

    fn visible(image: &Image) -> bool {
        image.bgra.chunks_exact(4).any(|p| p[3] > 0)
    }

    /// Alpha-blends a picture with straight alpha onto the sheet at (`x`, `y`).
    fn lay_on(sheet: &mut Image, image: &Image, x: u32, y: u32) {
        for (row, line) in image.bgra.chunks_exact(image.width as usize * 4).enumerate() {
            for (column, p) in line.chunks_exact(4).enumerate() {
                let at = (((y + row as u32) * sheet.width + x + column as u32) * 4) as usize;
                let a = i32::from(p[3]);
                for k in 0..3 {
                    let under = i32::from(sheet.bgra[at + k]);
                    sheet.bgra[at + k] = (under + (i32::from(p[k]) - under) * a / 255) as u8;
                }
            }
        }
    }

    /// The name and the picture, as the shell gives it, of every app that is installed on this computer, in the order of their names.
    fn installed_pictures() -> Vec<(String, Image)> {
        let mut apps = Vec::new();
        for entry in crate::catalog::installed() {
            let from_id = if entry.id.contains('\\') { entry.id.clone() } else { apps_folder_path(&entry.id) };
            let target = entry.target.as_deref().unwrap_or(&entry.launch);
            let raw = shell_picture(&from_id, SOURCE_SIZE, SIIGBF_ICONONLY).or_else(|_| shell_picture(target, SOURCE_SIZE, SIIGBF_ICONONLY));
            if let Ok(raw) = raw {
                apps.push((entry.name, raw));
            }
        }
        apps.sort_by(|a, b| a.0.to_lowercase().cmp(&b.0.to_lowercase()));
        apps
    }

    /// Writes sheets of every app that is installed on this computer, to look at: each as it is and on its tile, on a dark and on a light
    /// ground, 12 to a row at 64 pixels and 8 to a row at 128. Only reads the list of apps and asks the shell for their pictures.
    /// `WOWOS_TILE_SHEETS` names the folder, which is nobody's but yours: the sheets show what is installed.
    #[test]
    #[ignore = "asks Windows and writes sheets"]
    fn live_sheets_of_every_installed_app_as_it_is_and_on_its_tile() {
        let Some(folder) = std::env::var_os("WOWOS_TILE_SHEETS") else {
            println!("WOWOS_TILE_SHEETS names the folder for the sheets");
            return;
        };
        let _com = crate::com::ComGuard::apartment();
        std::fs::create_dir_all(&folder).unwrap();
        let apps = installed_pictures();
        let names = apps.iter().enumerate().map(|(n, (name, _))| format!("{n}: {name}\n")).collect::<String>();
        std::fs::write(std::path::Path::new(&folder).join("names.txt"), names).unwrap();
        println!("{} apps", apps.len());
        let (dark, light) = ((34, 37, 46), (236, 238, 242));
        for (size, across, file) in [(64u32, 12usize, "64"), (128, 8, "128")] {
            let cell = size + 8;
            for (number, bands) in apps.chunks(across).collect::<Vec<_>>().chunks(4).enumerate() {
                // Per band: as it is and on its tile, each on a dark and on a light ground.
                let rows = bands.len() as u32 * 4;
                let mut sheet = Image::filled(cell * across as u32, cell * rows, dark);
                for (band, apps) in bands.iter().enumerate() {
                    for (row, ground) in [dark, light].into_iter().enumerate() {
                        let top = (band as u32 * 4 + row as u32 * 2) * cell;
                        for r in 0..2 {
                            let strip = Image::filled(sheet.width, cell, ground);
                            let from = ((top + r * cell) * sheet.width * 4) as usize;
                            sheet.bgra[from..from + strip.bgra.len()].copy_from_slice(&strip.bgra);
                        }
                        for (column, (_, raw)) in apps.iter().enumerate() {
                            let x = column as u32 * cell + 4;
                            lay_on(&mut sheet, &fit(raw, size).unwrap(), x, top + 4);
                            lay_on(&mut sheet, &tiles::on_tile(raw, size).unwrap_or_else(|_| Image::new(size, size)), x, top + cell + 4);
                        }
                    }
                }
                let png = imaging::encode(&sheet, false, Format::Png).unwrap();
                std::fs::write(std::path::Path::new(&folder).join(format!("sheet-{file}-{}.png", number + 1)), png).unwrap();
            }
        }
    }

    /// Writes one picture of the apps whose names hold one of the words in `WOWOS_TILE_ONLY` (separated by commas), at 256 pixels, each as it
    /// is and on its tile, on a dark and on a light ground, into the folder `WOWOS_TILE_SHEETS`; and says what was made of each.
    #[test]
    #[ignore = "asks Windows and writes a picture"]
    fn live_a_few_apps_enlarged_as_they_are_and_on_their_tile() {
        let (Some(folder), Ok(words)) = (std::env::var_os("WOWOS_TILE_SHEETS"), std::env::var("WOWOS_TILE_ONLY")) else {
            println!("WOWOS_TILE_SHEETS names the folder and WOWOS_TILE_ONLY the words in the names of the apps");
            return;
        };
        let _com = crate::com::ComGuard::apartment();
        std::fs::create_dir_all(&folder).unwrap();
        let words: Vec<String> = words.split(',').map(|word| word.trim().to_lowercase()).collect();
        let apps: Vec<_> = installed_pictures().into_iter().filter(|(name, _)| words.iter().any(|word| name.to_lowercase().contains(word))).collect();
        let (size, cell) = (256u32, 264u32);
        let (dark, light) = ((34, 37, 46), (236, 238, 242));
        let mut sheet = Image::filled(cell * apps.len().max(1) as u32, cell * 4, dark);
        for (row, ground) in [dark, light].into_iter().enumerate() {
            let strip = Image::filled(sheet.width, 2 * cell, ground);
            let from = (row as u32 * 2 * cell * sheet.width * 4) as usize;
            sheet.bgra[from..from + strip.bgra.len()].copy_from_slice(&strip.bgra);
        }
        for (column, (name, raw)) in apps.iter().enumerate() {
            let over = raw.bgra.chunks_exact(4).filter(|p| p[..3].iter().any(|c| *c > p[3])).count();
            println!("{name}: {:?}, {over} pixels with more colour than alpha", tiles::plan(raw));
            for (row, _) in [dark, light].into_iter().enumerate() {
                let (x, top) = (column as u32 * cell + 4, row as u32 * 2 * cell);
                lay_on(&mut sheet, &fit(raw, size).unwrap(), x, top + 4);
                lay_on(&mut sheet, &tiles::on_tile(raw, size).unwrap_or_else(|_| Image::new(size, size)), x, top + cell + 4);
            }
        }
        let png = imaging::encode(&sheet, false, Format::Png).unwrap();
        std::fs::write(std::path::Path::new(&folder).join("enlarged.png"), png).unwrap();
    }

    #[test]
    #[ignore = "asks Windows"]
    fn live_the_picture_of_a_type_comes_from_windows_at_both_sizes() {
        let _com = crate::com::ComGuard::apartment();
        for (what, ext) in [("txt", Some("txt")), ("no extension", Some("")), ("folder", None)] {
            for size in [48, 256] {
                let image = type_icon(ext, size).unwrap_or_else(|| panic!("a picture for {what} at {size}"));
                assert_eq!((image.width, image.height), (size, size), "{what}");
                assert!(visible(&image), "{what} at {size} has something to see");
            }
            let png = type_icon_png(ext, 64).unwrap_or_else(|| panic!("a PNG for {what}"));
            assert_eq!(&png[..4], &[0x89, b'P', b'N', b'G'], "{what}");
        }
        // An extension nobody knows is the plain document: a picture, not nothing.
        assert!(type_icon(Some("wowos-not-a-type"), 48).is_some_and(|image| visible(&image)));
        assert!(type_icon(Some("%%%"), 48).is_some_and(|image| visible(&image)));
    }

    /// Windows makes the pictures, of files that this test writes, and keeps them as it does those of any other file.
    #[test]
    #[ignore = "asks Windows"]
    fn live_the_picture_of_a_file_is_what_is_in_it_and_in_its_shape() {
        let _com = crate::com::ComGuard::apartment();
        let folder = std::env::temp_dir().join(format!("wowos-pictures-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        // Of one colour, which is half see-through in the third.
        let write = |name: &str, width: u32, height: u32, bgra: [u8; 4]| {
            let image = Image { width, height, bgra: bgra.repeat((width * height) as usize) };
            let path = folder.join(name);
            std::fs::write(&path, imaging::encode(&image, false, Format::Png).unwrap()).unwrap();
            path.to_string_lossy().into_owned()
        };
        let wide = write("wide.png", 400, 200, [40, 120, 220, 255]);
        let tall = write("tall.png", 90, 300, [200, 80, 30, 255]);
        let clear = write("clear.png", 300, 300, [0, 0, 255, 128]);
        let small = write("small.png", 20, 10, [10, 200, 10, 255]);
        let text = folder.join("words.wowos-not-a-type");
        std::fs::write(&text, "words").unwrap();

        // What comes back is a PNG; Windows reads it again, with the colours as they are drawn.
        let look = |path: &str| {
            let png = file_picture(path, 80).unwrap_or_else(|| panic!("a picture of {path}"));
            let copy = folder.join("copy.png");
            std::fs::write(&copy, png).unwrap();
            let copy = copy.to_string_lossy().into_owned();
            let (width, height) = imaging::dimensions(&copy).unwrap();
            let image = imaging::load_scaled(&copy, None, width, height).unwrap();
            let middle = ((height / 2 * width + width / 2) * 4) as usize;
            ((width, height), <[u8; 4]>::try_from(&image.bgra[middle..middle + 4]).unwrap())
        };
        let near = |a: [u8; 4], b: [u8; 4]| a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 6);
        let (size, colour) = look(&wide);
        assert_eq!(size, (80, 40));
        assert!(near(colour, [40, 120, 220, 255]), "{colour:?}");
        let (size, colour) = look(&tall);
        assert_eq!(size, (24, 80));
        assert!(near(colour, [200, 80, 30, 255]), "{colour:?}");
        let (size, colour) = look(&clear);
        assert_eq!(size, (80, 80));
        assert!(near(colour, [0, 0, 255, 128]), "{colour:?}");
        let (size, colour) = look(&small);
        assert_eq!(size, (20, 10), "one that is smaller is not made larger");
        assert!(near(colour, [10, 200, 10, 255]), "{colour:?}");
        // One that nothing can draw has the picture of its kind, and one that is not there has none.
        let (size, _) = look(&text.to_string_lossy());
        assert_eq!(size, (80, 80));
        assert!(file_picture(&folder.join("gone.png").to_string_lossy(), 80).is_none());
        std::fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn crop_square_never_leaves_the_image() {
        // A drawing pressed into the top-left corner.
        let (x, y, side) = crop_square(256, 256, (0, 0, 200, 120));
        assert_eq!(side, 223);
        assert_eq!((x, y), (0, 0));
        // A drawing that already fills everything.
        assert_eq!(crop_square(256, 256, (0, 0, 256, 256)), (0, 0, 256));
    }
}
