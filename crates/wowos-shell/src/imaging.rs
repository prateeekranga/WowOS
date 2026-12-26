//! Pictures: reading, scaling, blurring and writing them.
//!
//! Decoding and encoding go through the Windows Imaging Component, which is already on every
//! machine and fast even in debug builds. The thread must have COM initialised (see [`crate::com`]).

use std::ffi::c_void;
use std::path::{Path, PathBuf};

use windows::Win32::Foundation::{E_FAIL, E_INVALIDARG, E_OUTOFMEMORY, GENERIC_READ, GENERIC_WRITE};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_ContainerFormatJpeg, GUID_ContainerFormatPng, GUID_WICPixelFormat24bppBGR,
    GUID_WICPixelFormat32bppBGRA, GUID_WICPixelFormat32bppPBGRA, IWICBitmapEncoder, IWICBitmapFrameEncode, IWICBitmapSource,
    IWICImagingFactory, IWICStream, WICBitmapDitherTypeNone, WICBitmapEncoderNoCache, WICBitmapInterpolationModeFant,
    WICBitmapInterpolationModeHighQualityCubic, WICBitmapPaletteTypeCustom, WICDecodeMetadataCacheOnDemand, WICJpegYCrCbSubsampling444,
    WICRect,
};
use windows::Win32::System::Com::StructuredStorage::{IPropertyBag2, PROPBAG2};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, IStream, STATFLAG_NONAME, STATSTG, STGC_DEFAULT, STREAM_SEEK_SET,
};
use windows::Win32::System::Variant::{VARENUM, VARIANT, VT_R4, VT_UI1};
use windows::Win32::UI::Shell::SHCreateMemStream;
use windows::Win32::UI::WindowsAndMessaging::HICON;
use windows::core::{Error, HSTRING, Interface, PWSTR, Result};

/// Pixels in memory, four bytes each in blue, green, red, alpha order, rows from the top.
#[derive(Clone, Debug, PartialEq)]
pub struct Image {
    pub width: u32,
    pub height: u32,
    pub bgra: Vec<u8>,
}

impl Image {
    pub fn new(width: u32, height: u32) -> Self {
        Self { width, height, bgra: vec![0; (width * height * 4) as usize] }
    }

    /// An image of one colour, fully opaque.
    pub fn filled(width: u32, height: u32, rgb: (u8, u8, u8)) -> Self {
        let mut bgra = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..width * height {
            bgra.extend_from_slice(&[rgb.2, rgb.1, rgb.0, 255]);
        }
        Self { width, height, bgra }
    }

    fn at(&self, x: u32, y: u32) -> &[u8] {
        let i = ((y * self.width + x) * 4) as usize;
        &self.bgra[i..i + 4]
    }

    /// Copies `src` into this image with its top-left corner at (`x`, `y`). Parts that fall
    /// outside are dropped.
    pub fn blit(&mut self, src: &Image, x: i32, y: i32) {
        for sy in 0..src.height as i32 {
            let dy = y + sy;
            if dy < 0 || dy >= self.height as i32 {
                continue;
            }
            let from = (-x).max(0);
            let to = (self.width as i32 - x).min(src.width as i32);
            if from >= to {
                continue;
            }
            let s = ((sy * src.width as i32 + from) * 4) as usize;
            let d = ((dy * self.width as i32 + x + from) * 4) as usize;
            let n = ((to - from) * 4) as usize;
            self.bgra[d..d + n].copy_from_slice(&src.bgra[s..s + n]);
        }
    }

    /// A smooth resample of the rectangle (`x`, `y`, `w`, `h`), given in this image's pixels and
    /// allowed to be fractional, into a new image of `out_w` by `out_h`.
    pub fn sample(&self, x: f64, y: f64, w: f64, h: f64, out_w: u32, out_h: u32) -> Image {
        let mut out = Image::new(out_w, out_h);
        if self.width == 0 || self.height == 0 {
            return out;
        }
        let max_x = (self.width - 1) as f64;
        let max_y = (self.height - 1) as f64;
        for oy in 0..out_h {
            // Sample at pixel centres.
            let fy = (y + (oy as f64 + 0.5) * h / out_h as f64 - 0.5).clamp(0.0, max_y);
            let y0 = fy.floor() as u32;
            let y1 = (y0 + 1).min(self.height - 1);
            let ty = fy - y0 as f64;
            for ox in 0..out_w {
                let fx = (x + (ox as f64 + 0.5) * w / out_w as f64 - 0.5).clamp(0.0, max_x);
                let x0 = fx.floor() as u32;
                let x1 = (x0 + 1).min(self.width - 1);
                let tx = fx - x0 as f64;
                let (a, b, c, d) = (self.at(x0, y0), self.at(x1, y0), self.at(x0, y1), self.at(x1, y1));
                let o = ((oy * out_w + ox) * 4) as usize;
                for k in 0..4 {
                    let top = a[k] as f64 * (1.0 - tx) + b[k] as f64 * tx;
                    let bottom = c[k] as f64 * (1.0 - tx) + d[k] as f64 * tx;
                    out.bgra[o + k] = (top * (1.0 - ty) + bottom * ty + 0.5) as u8;
                }
            }
        }
        out
    }

    /// Average brightness as the eye sees it, 0 (black) to 1 (white), over the given rectangle.
    pub fn brightness(&self, x: u32, y: u32, w: u32, h: u32) -> f32 {
        let x1 = (x + w).min(self.width);
        let y1 = (y + h).min(self.height);
        let mut sum = 0f64;
        let mut count = 0u32;
        for py in y.min(y1)..y1 {
            for px in x.min(x1)..x1 {
                let p = self.at(px, py);
                sum += 0.0722 * p[0] as f64 + 0.7152 * p[1] as f64 + 0.2126 * p[2] as f64;
                count += 1;
            }
        }
        if count == 0 { 0.0 } else { (sum / count as f64 / 255.0) as f32 }
    }
}

pub fn factory() -> Result<IWICImagingFactory> {
    // SAFETY: standard COM activation; the caller's thread has COM initialised.
    unsafe { CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER) }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
}

/// Encodes an image. `premultiplied` says whether colour was already multiplied by alpha, as it
/// is in bitmaps that come from the shell.
pub fn encode(image: &Image, premultiplied: bool, format: Format) -> Result<Vec<u8>> {
    if image.width == 0 || image.height == 0 {
        return Err(Error::from(E_FAIL));
    }
    let factory = factory()?;
    let source_format = if premultiplied { GUID_WICPixelFormat32bppPBGRA } else { GUID_WICPixelFormat32bppBGRA };
    // SAFETY: the buffer holds width x height x 4 bytes and outlives the calls that read it.
    unsafe {
        let bitmap =
            factory.CreateBitmapFromMemory(image.width, image.height, &source_format, image.width * 4, &image.bgra)?;
        let stream: IStream = SHCreateMemStream(None).ok_or_else(|| Error::from(E_OUTOFMEMORY))?;
        let container = if format == Format::Png { GUID_ContainerFormatPng } else { GUID_ContainerFormatJpeg };
        let encoder = factory.CreateEncoder(&container, std::ptr::null())?;
        encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
        let mut frame = None;
        encoder.CreateNewFrame(&mut frame, std::ptr::null_mut())?;
        let frame = frame.ok_or_else(|| Error::from(E_FAIL))?;
        frame.Initialize(None::<&IPropertyBag2>)?;
        frame.SetSize(image.width, image.height)?;
        let mut wanted = if format == Format::Png { GUID_WICPixelFormat32bppBGRA } else { GUID_WICPixelFormat24bppBGR };
        frame.SetPixelFormat(&mut wanted)?;
        // WriteSource converts from the bitmap's format to the frame's.
        frame.WriteSource(&bitmap, std::ptr::null())?;
        frame.Commit()?;
        encoder.Commit()?;
        read_all(&stream)
    }
}

fn read_all(stream: &IStream) -> Result<Vec<u8>> {
    // SAFETY: the out pointers are valid and the buffer is as long as we say.
    unsafe {
        let mut stat = STATSTG::default();
        stream.Stat(&mut stat, STATFLAG_NONAME)?;
        stream.Seek(0, STREAM_SEEK_SET, None)?;
        let mut out = vec![0u8; stat.cbSize as usize];
        let mut read = 0u32;
        stream.Read(out.as_mut_ptr() as *mut c_void, out.len() as u32, Some(&mut read)).ok()?;
        out.truncate(read as usize);
        Ok(out)
    }
}

/// A picture written one strip of rows at a time, so that a wallpaper of 8K is never held whole: PNG or JPEG through Windows' encoder into a
/// file beside the one wanted (`<name>.new`), flushed to the disk, and only then renamed to its name. A writer that is dropped before
/// [`finish`](RowWriter::finish), whether it was stopped or failed, takes its file away with it, so a name is never left with half a picture.
/// Needs COM on the thread, as the rest of this module does.
///
/// Rows are 24 bits to the pixel, blue first, from the top, as the painter hands them over.
pub struct RowWriter {
    /// Released before the file is touched again: the file is not closed while the encoder holds it.
    frame: Option<IWICBitmapFrameEncode>,
    encoder: Option<IWICBitmapEncoder>,
    stream: Option<IWICStream>,
    beside: PathBuf,
    target: PathBuf,
    width: u32,
    height: u32,
    written: u32,
}

/// The name a picture is written under until it is whole.
fn beside(target: &Path) -> PathBuf {
    let mut name = target.file_name().map(|name| name.to_os_string()).unwrap_or_default();
    name.push(".new");
    target.with_file_name(name)
}

/// Writes one property of an encoder's option bag.
fn set_option(bag: &IPropertyBag2, name: &str, vt: VARENUM, value: &VARIANT) -> Result<()> {
    let mut wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
    let property = PROPBAG2 { pstrName: PWSTR(wide.as_mut_ptr()), vt, ..Default::default() };
    // SAFETY: one property, whose name outlives the call, and one value of the kind it says.
    unsafe { bag.Write(1, &property, value) }
}

impl RowWriter {
    /// Starts a picture of `width` by `height` pixels that will be `target`. A JPEG is written at `quality` (0 to 1) and with full colour
    /// (4:4:4), which is what a large picture needs to keep its fine grain; a PNG has no quality. An old `<name>.new` is written over.
    pub fn create(target: &Path, format: Format, width: u32, height: u32, quality: f32) -> Result<RowWriter> {
        if width == 0 || height == 0 {
            return Err(Error::from(E_INVALIDARG));
        }
        let beside = beside(target);
        let mut writer = RowWriter { frame: None, encoder: None, stream: None, beside, target: target.to_path_buf(), width, height, written: 0 };
        // If anything below fails, `writer` is dropped on the way out and its file goes with it.
        let factory = factory()?;
        // SAFETY: plain COM calls on objects made here; the option bag and the file name outlive the calls that read them.
        unsafe {
            let stream = factory.CreateStream()?;
            stream.InitializeFromFilename(&HSTRING::from(writer.beside.as_os_str()), GENERIC_WRITE.0)?;
            let container = if format == Format::Png { GUID_ContainerFormatPng } else { GUID_ContainerFormatJpeg };
            let encoder = factory.CreateEncoder(&container, std::ptr::null())?;
            encoder.Initialize(&stream, WICBitmapEncoderNoCache)?;
            let (mut frame, mut options) = (None, None);
            encoder.CreateNewFrame(&mut frame, &mut options)?;
            let frame: IWICBitmapFrameEncode = frame.ok_or_else(|| Error::from(E_FAIL))?;
            if format == Format::Jpeg {
                let options = options.ok_or_else(|| Error::from(E_FAIL))?;
                set_option(&options, "ImageQuality", VT_R4, &VARIANT::from(quality.clamp(0.0, 1.0)))?;
                set_option(&options, "JpegYCrCbSubsampling", VT_UI1, &VARIANT::from(WICJpegYCrCbSubsampling444.0 as u8))?;
                frame.Initialize(&options)?;
            } else {
                frame.Initialize(options.as_ref())?;
            }
            frame.SetSize(width, height)?;
            let mut wanted = GUID_WICPixelFormat24bppBGR;
            frame.SetPixelFormat(&mut wanted)?;
            if wanted != GUID_WICPixelFormat24bppBGR {
                return Err(Error::from(E_FAIL));
            }
            writer.stream = Some(stream);
            writer.encoder = Some(encoder);
            writer.frame = Some(frame);
        }
        Ok(writer)
    }

    /// Writes the next rows: whole ones, three bytes to the pixel. More rows than the picture has are an error.
    pub fn rows(&mut self, bytes: &[u8]) -> Result<()> {
        let stride = self.width as usize * 3;
        if bytes.is_empty() || bytes.len() % stride != 0 {
            return Err(Error::from(E_INVALIDARG));
        }
        let count = (bytes.len() / stride) as u32;
        if count > self.height - self.written {
            return Err(Error::from(E_INVALIDARG));
        }
        let frame = self.frame.as_ref().ok_or_else(|| Error::from(E_FAIL))?;
        // SAFETY: `bytes` holds `count` whole rows of `stride` bytes, as the call is told.
        unsafe { frame.WritePixels(count, stride as u32, bytes) }?;
        self.written += count;
        Ok(())
    }

    /// How many rows have been written.
    pub fn written(&self) -> u32 {
        self.written
    }

    /// Ends the picture: every row must be there. The file is flushed to the disk and then takes its name, over one that is there.
    pub fn finish(mut self) -> Result<()> {
        if self.written != self.height {
            return Err(Error::from(E_FAIL));
        }
        // SAFETY: plain COM calls on the objects of this writer.
        unsafe {
            self.frame.as_ref().ok_or_else(|| Error::from(E_FAIL))?.Commit()?;
            self.encoder.as_ref().ok_or_else(|| Error::from(E_FAIL))?.Commit()?;
            self.stream.as_ref().ok_or_else(|| Error::from(E_FAIL))?.Commit(STGC_DEFAULT)?;
        }
        self.release();
        std::fs::OpenOptions::new().write(true).open(&self.beside).and_then(|file| file.sync_all()).map_err(|_| Error::from(E_FAIL))?;
        std::fs::rename(&self.beside, &self.target).map_err(|_| Error::from(E_FAIL))
    }

    /// Lets go of the encoder and the file, in the order that closes the file.
    fn release(&mut self) {
        self.frame = None;
        self.encoder = None;
        self.stream = None;
    }
}

impl Drop for RowWriter {
    fn drop(&mut self) {
        self.release();
        // After `finish` the file has its name and this finds nothing; after a stop or a failure it is what is left.
        let _ = std::fs::remove_file(&self.beside);
    }
}

/// Width and height of a picture file.
pub fn dimensions(path: &str) -> Result<(u32, u32)> {
    let factory = factory()?;
    // SAFETY: plain COM calls with valid out pointers.
    unsafe {
        let decoder =
            factory.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let (mut w, mut h) = (0u32, 0u32);
        frame.GetSize(&mut w, &mut h)?;
        Ok((w, h))
    }
}

/// Reads part of a picture file and scales it to `out_w` by `out_h`.
/// `crop` is (x, y, width, height) in the file's pixels; `None` takes the whole picture.
pub fn load_scaled(path: &str, crop: Option<(u32, u32, u32, u32)>, out_w: u32, out_h: u32) -> Result<Image> {
    let factory = factory()?;
    // SAFETY: plain COM calls; the pixel buffer is as large as the stride and height imply.
    unsafe {
        let decoder =
            factory.CreateDecoderFromFilename(&HSTRING::from(path), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)?;
        let frame = decoder.GetFrame(0)?;
        let source: IWICBitmapSource = match crop {
            Some((x, y, w, h)) => {
                let clipper = factory.CreateBitmapClipper()?;
                clipper.Initialize(&frame, &WICRect { X: x as i32, Y: y as i32, Width: w as i32, Height: h as i32 })?;
                clipper.cast()?
            }
            None => frame.cast()?,
        };
        scale_source(&factory, &source, out_w, out_h)
    }
}

/// The pixels of an icon handle, as the shell's own bitmaps come: premultiplied, blue first, rows from
/// the top. An icon handle is not such a bitmap, and the format Windows imaging gives for one is read
/// and not assumed: whatever it is, it is converted to premultiplied before the pixels are copied.
/// The handle stays the caller's.
pub fn image_from_icon(icon: HICON) -> Result<Image> {
    let factory = factory()?;
    // SAFETY: plain COM calls on a bitmap this function made; the buffer is as large as the stride and
    // the height say, and the size was checked before it was made. `icon` is only read.
    unsafe {
        let bitmap = factory.CreateBitmapFromHICON(icon)?;
        let (mut width, mut height) = (0u32, 0u32);
        bitmap.GetSize(&mut width, &mut height)?;
        // No icon of the shell comes near this; a size beyond it is a handle that is not one.
        if width == 0 || height == 0 || width > MOST_ICON_SIDE || height > MOST_ICON_SIDE {
            return Err(Error::from(E_FAIL));
        }
        let format = bitmap.GetPixelFormat()?;
        let mut image = Image::new(width, height);
        if format == GUID_WICPixelFormat32bppPBGRA {
            bitmap.CopyPixels(std::ptr::null(), width * 4, &mut image.bgra)?;
        } else {
            let converter = factory.CreateFormatConverter()?;
            converter.Initialize(
                &bitmap,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapDitherTypeNone,
                None,
                0.0,
                WICBitmapPaletteTypeCustom,
            )?;
            converter.CopyPixels(std::ptr::null(), width * 4, &mut image.bgra)?;
        }
        Ok(image)
    }
}

/// The largest side, in pixels, of an icon taken from a handle.
const MOST_ICON_SIDE: u32 = 1024;

/// Scales any bitmap source to `out_w` by `out_h` and returns straight-alpha pixels.
///
/// # Safety
/// `source` must be a live WIC bitmap source created on this thread's factory.
pub(crate) unsafe fn scale_source(
    factory: &IWICImagingFactory,
    source: &IWICBitmapSource,
    out_w: u32,
    out_h: u32,
) -> Result<Image> {
    let (out_w, out_h) = (out_w.max(1), out_h.max(1));
    // SAFETY: plain COM calls; the buffer matches the stride and height.
    unsafe {
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(source, out_w, out_h, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppBGRA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut image = Image::new(out_w, out_h);
        converter.CopyPixels(std::ptr::null(), out_w * 4, &mut image.bgra)?;
        Ok(image)
    }
}

/// A small picture `times` as large, its pixels premultiplied before and after. The edges in it stay as crisp as can be without steps.
pub(crate) fn enlarged(image: &Image, times: u32) -> Result<Image> {
    let factory = factory()?;
    let mut out = Image::new(image.width * times, image.height * times);
    // SAFETY: both buffers hold width x height x 4 bytes and outlive the calls that use them.
    unsafe {
        let bitmap = factory.CreateBitmapFromMemory(image.width, image.height, &GUID_WICPixelFormat32bppPBGRA, image.width * 4, &image.bgra)?;
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&bitmap, out.width, out.height, WICBitmapInterpolationModeHighQualityCubic)?;
        scaler.CopyPixels(std::ptr::null(), out.width * 4, &mut out.bgra)?;
    }
    Ok(out)
}

/// Blurs in place. Three passes of a box blur are very close to a Gaussian and need no
/// multiplication per pixel, so this stays fast in debug builds.
pub fn blur(image: &mut Image, radius: u32) {
    if radius == 0 || image.width == 0 || image.height == 0 {
        return;
    }
    let mut scratch = vec![0u8; image.bgra.len()];
    for _ in 0..3 {
        box_pass(&image.bgra, &mut scratch, image.width as usize, image.height as usize, radius as usize, true);
        box_pass(&scratch, &mut image.bgra, image.width as usize, image.height as usize, radius as usize, false);
    }
}

/// One running-sum pass along rows (`horizontal`) or columns. Edges repeat the border pixel.
fn box_pass(src: &[u8], dst: &mut [u8], width: usize, height: usize, radius: usize, horizontal: bool) {
    let (lines, length) = if horizontal { (height, width) } else { (width, height) };
    let index = |line: usize, i: usize| if horizontal { (line * width + i) * 4 } else { (i * width + line) * 4 };
    let window = (radius * 2 + 1) as u32;
    for line in 0..lines {
        let mut sum = [0u32; 4];
        for k in 0..=radius * 2 {
            // Positions before the start clamp to the first pixel.
            let i = (k as isize - radius as isize).clamp(0, length as isize - 1) as usize;
            let p = index(line, i);
            for c in 0..4 {
                sum[c] += src[p + c] as u32;
            }
        }
        for i in 0..length {
            let d = index(line, i);
            for c in 0..4 {
                dst[d + c] = ((sum[c] + window / 2) / window) as u8;
            }
            let leaving = index(line, (i as isize - radius as isize).clamp(0, length as isize - 1) as usize);
            let entering = index(line, (i + radius + 1).min(length - 1));
            for c in 0..4 {
                sum[c] = sum[c] + src[entering + c] as u32 - src[leaving + c] as u32;
            }
        }
    }
}

/// Makes colours stronger (`amount` above 1) or weaker (below 1), keeping brightness.
pub fn saturate(image: &mut Image, amount: f32) {
    for p in image.bgra.chunks_exact_mut(4) {
        let (b, g, r) = (p[0] as f32, p[1] as f32, p[2] as f32);
        let grey = 0.0722 * b + 0.7152 * g + 0.2126 * r;
        p[0] = (grey + (b - grey) * amount).clamp(0.0, 255.0) as u8;
        p[1] = (grey + (g - grey) * amount).clamp(0.0, 255.0) as u8;
        p[2] = (grey + (r - grey) * amount).clamp(0.0, 255.0) as u8;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_keeps_a_flat_colour_flat() {
        let mut img = Image::filled(16, 9, (10, 120, 250));
        let before = img.clone();
        blur(&mut img, 3);
        assert_eq!(img, before);
    }

    #[test]
    fn blur_spreads_a_bright_pixel_and_keeps_its_weight() {
        let mut img = Image::filled(21, 21, (0, 0, 0));
        let centre = ((10 * 21 + 10) * 4) as usize;
        img.bgra[centre + 1] = 255;
        blur(&mut img, 2);
        assert!(img.bgra[centre + 1] < 255);
        assert!(img.bgra[centre + 1 + 4] > 0);
        // Symmetric.
        assert_eq!(img.bgra[centre + 1 + 4], img.bgra[centre + 1 - 4]);
        assert_eq!(img.bgra[centre + 1 + 21 * 4], img.bgra[centre + 1 - 21 * 4]);
    }

    #[test]
    fn sample_of_the_whole_image_at_the_same_size_is_the_image() {
        let mut img = Image::new(4, 3);
        for (i, b) in img.bgra.iter_mut().enumerate() {
            *b = (i * 7 % 251) as u8;
        }
        assert_eq!(img.sample(0.0, 0.0, 4.0, 3.0, 4, 3), img);
    }

    #[test]
    fn brightness_of_black_white_and_mid_grey() {
        assert_eq!(Image::filled(4, 4, (0, 0, 0)).brightness(0, 0, 4, 4), 0.0);
        assert!((Image::filled(4, 4, (255, 255, 255)).brightness(0, 0, 4, 4) - 1.0).abs() < 1e-4);
        let grey = Image::filled(4, 4, (128, 128, 128)).brightness(1, 1, 2, 2);
        assert!((grey - 128.0 / 255.0).abs() < 1e-3);
    }

    #[test]
    fn saturate_leaves_grey_alone_and_one_is_identity() {
        let mut grey = Image::filled(2, 2, (90, 90, 90));
        saturate(&mut grey, 1.8);
        assert_eq!(grey, Image::filled(2, 2, (90, 90, 90)));
        let mut colour = Image::filled(2, 2, (200, 40, 90));
        saturate(&mut colour, 1.0);
        let p = &colour.bgra[0..3];
        assert!((p[2] as i32 - 200).abs() <= 1 && (p[1] as i32 - 40).abs() <= 1 && (p[0] as i32 - 90).abs() <= 1);
    }

    #[test]
    fn blit_clips_at_the_edges() {
        let mut canvas = Image::filled(4, 4, (0, 0, 0));
        canvas.blit(&Image::filled(3, 3, (255, 255, 255)), 2, -1);
        // Row 0, columns 2 and 3 are white; column 1 is untouched.
        assert_eq!(&canvas.bgra[8..12], &[255, 255, 255, 255]);
        assert_eq!(&canvas.bgra[4..8], &[0, 0, 0, 255]);
        // Row 2 is below the source's last row (source rows 0..3 land on canvas rows -1..2).
        assert_eq!(&canvas.bgra[(2 * 4 + 2) * 4..(2 * 4 + 3) * 4], &[0, 0, 0, 255]);
    }
    // Writing a picture row by row -------------------------------------------------------------------------------

    use crate::com::ComGuard;

    /// A folder of its own for one test.
    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("wowos-test-{}-imaging-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    /// Rows that no two pixels share, so that a row in the wrong place or a colour in the wrong channel shows.
    fn rows_of(width: u32, height: u32) -> Vec<u8> {
        (0..width * height * 3).map(|i| (i.wrapping_mul(2_654_435_761) >> 13) as u8).collect()
    }

    /// The pixels of a file, as 24 bits, blue first, whatever the file's own format is.
    fn read_back(path: &Path) -> (u32, u32, Vec<u8>) {
        let factory = factory().unwrap();
        // SAFETY: plain COM calls; the buffer is as large as the stride and the height say.
        unsafe {
            let decoder = factory
                .CreateDecoderFromFilename(&HSTRING::from(path.as_os_str()), None, GENERIC_READ, WICDecodeMetadataCacheOnDemand)
                .unwrap();
            let frame = decoder.GetFrame(0).unwrap();
            let (mut width, mut height) = (0u32, 0u32);
            frame.GetSize(&mut width, &mut height).unwrap();
            let converter = factory.CreateFormatConverter().unwrap();
            converter
                .Initialize(&frame, &GUID_WICPixelFormat24bppBGR, WICBitmapDitherTypeNone, None, 0.0, WICBitmapPaletteTypeCustom)
                .unwrap();
            let mut out = vec![0u8; (width * height * 3) as usize];
            converter.CopyPixels(std::ptr::null(), width * 3, &mut out).unwrap();
            (width, height, out)
        }
    }

    fn write_in_strips(writer: &mut RowWriter, rows: &[u8], width: u32, strip: u32) {
        for part in rows.chunks((width * strip * 3) as usize) {
            writer.rows(part).unwrap();
        }
    }

    #[test]
    fn rows_written_one_by_one_as_png_come_back_as_the_same_pixels() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("png");
        let (width, height) = (37, 29);
        let rows = rows_of(width, height);
        // Strips of one row, of seven, of all of them: the picture is the same however it is handed over.
        for strip in [1, 7, height] {
            let target = dir.join(format!("strip-{strip}.png"));
            let mut writer = RowWriter::create(&target, Format::Png, width, height, 0.0).unwrap();
            write_in_strips(&mut writer, &rows, width, strip);
            assert_eq!(writer.written(), height);
            writer.finish().unwrap();
            let bytes = std::fs::read(&target).unwrap();
            assert_eq!(&bytes[..8], b"\x89PNG\r\n\x1a\n");
            // IHDR: the size, eight bits to a channel, and colour type 2 (red, green and blue): a PNG of 24 bits.
            assert_eq!(u32::from_be_bytes(bytes[16..20].try_into().unwrap()), width);
            assert_eq!(u32::from_be_bytes(bytes[20..24].try_into().unwrap()), height);
            assert_eq!((bytes[24], bytes[25]), (8, 2));
            let (w, h, back) = read_back(&target);
            assert_eq!((w, h), (width, height));
            assert!(back == rows, "the pixels of strips of {strip} rows are not the ones that were written");
            assert!(!beside(&target).exists(), "the file beside is gone once it has its name");
        }
    }

    #[test]
    fn a_missing_row_is_an_error_and_no_file_is_left() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("missing");
        let target = dir.join("short.png");
        let mut writer = RowWriter::create(&target, Format::Png, 8, 8, 0.0).unwrap();
        writer.rows(&rows_of(8, 7)).unwrap();
        assert!(writer.finish().is_err(), "seven rows of eight are not a picture");
        assert!(!target.exists() && !beside(&target).exists());
    }

    #[test]
    fn rows_that_are_not_whole_or_too_many_are_refused() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("refused");
        let target = dir.join("odd.png");
        let mut writer = RowWriter::create(&target, Format::Png, 8, 4, 0.0).unwrap();
        assert!(writer.rows(&[]).is_err(), "nothing is not a row");
        assert!(writer.rows(&[0; 8 * 3 + 1]).is_err(), "a row and one byte");
        assert!(writer.rows(&rows_of(8, 5)).is_err(), "five rows of a picture of four");
        assert_eq!(writer.written(), 0, "what was refused was not written");
        writer.rows(&rows_of(8, 4)).unwrap();
        assert!(writer.rows(&rows_of(8, 1)).is_err(), "a fifth row after the last");
        writer.finish().unwrap();
        assert!(RowWriter::create(&dir.join("none.png"), Format::Png, 0, 4, 0.0).is_err());
        assert!(RowWriter::create(&dir.join("none.png"), Format::Png, 4, 0, 0.0).is_err());
    }

    #[test]
    fn a_stopped_job_leaves_no_file_and_does_not_touch_what_was_there() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("stopped");
        let target = dir.join("picture.png");
        std::fs::write(&target, b"the one from before").unwrap();
        {
            let mut writer = RowWriter::create(&target, Format::Png, 16, 16, 0.0).unwrap();
            writer.rows(&rows_of(16, 5)).unwrap();
            assert!(beside(&target).exists(), "while it is written the picture is beside the name");
            assert_eq!(std::fs::read(&target).unwrap(), b"the one from before", "the name is not touched before the picture is whole");
        }
        assert!(!beside(&target).exists(), "a writer that is dropped takes its file with it");
        assert_eq!(std::fs::read(&target).unwrap(), b"the one from before");
        // A file that an earlier run left beside is written over, and a job that never gets to its first row leaves nothing either.
        std::fs::write(beside(&target), b"left by a power cut").unwrap();
        drop(RowWriter::create(&target, Format::Png, 4, 4, 0.0).unwrap());
        assert!(!beside(&target).exists());
    }

    #[test]
    fn a_finished_picture_takes_the_place_of_a_file_of_its_name() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("replace");
        let target = dir.join("picture.png");
        std::fs::write(&target, b"old").unwrap();
        let mut writer = RowWriter::create(&target, Format::Png, 6, 6, 0.0).unwrap();
        writer.rows(&rows_of(6, 6)).unwrap();
        writer.finish().unwrap();
        assert_eq!(read_back(&target).2, rows_of(6, 6));
    }

    /// The first value of the first quantisation table of a JPEG, and the sampling bytes of its colour components.
    fn jpeg_facts(bytes: &[u8]) -> (u8, Vec<u8>) {
        assert_eq!(&bytes[..2], &[0xff, 0xd8], "a JPEG starts with its marker");
        let (mut at, mut table, mut sampling) = (2usize, None, Vec::new());
        while at + 4 <= bytes.len() && bytes[at] == 0xff {
            let (marker, length) = (bytes[at + 1], usize::from(bytes[at + 2]) << 8 | usize::from(bytes[at + 3]));
            let data = &bytes[at + 4..at + 2 + length];
            match marker {
                0xdb if table.is_none() => table = Some(data[1]),
                0xc0 | 0xc1 | 0xc2 => sampling = data[6..6 + 3 * usize::from(data[5])].chunks(3).map(|component| component[1]).collect(),
                0xda => break,
                _ => {}
            }
            at += 2 + length;
        }
        (table.expect("a quantisation table"), sampling)
    }

    #[test]
    fn a_jpeg_has_full_colour_and_the_quality_it_was_asked_for() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("jpeg");
        let (width, height) = (64, 48);
        let rows = rows_of(width, height);
        let mut first = Vec::new();
        for quality in [0.97f32, 0.85, 0.5] {
            let target = dir.join(format!("q{}.jpg", (quality * 100.0) as u32));
            let mut writer = RowWriter::create(&target, Format::Jpeg, width, height, quality).unwrap();
            write_in_strips(&mut writer, &rows, width, 8);
            writer.finish().unwrap();
            let (table, sampling) = jpeg_facts(&std::fs::read(&target).unwrap());
            assert_eq!(sampling, [0x11, 0x11, 0x11], "full colour: every channel at every pixel");
            first.push(table);
            assert_eq!(read_back(&target).0, width);
        }
        // The luminance table has 16 at its start for the standard quality 50 and shrinks towards 1 as the quality rises.
        assert!(first[0] <= 2 && first[0] < first[1] && first[1] < first[2], "{first:?}");
        assert!((14..=18).contains(&first[2]), "quality .5 is the standard table: {first:?}");
    }

    /// Memory held by this process now and at its peak, in bytes: the working set.
    fn working_set() -> (usize, usize) {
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
        (counters.now, counters.peak)
    }

    /// For the lead and for whoever changes the encoder: how long a picture of 8K takes to write row by row, and what it costs in memory. Not
    /// a test of anything: it prints. Run alone, so that no other test lifts the peak:
    /// `cargo test -p wowos-shell --release -- --ignored --nocapture eight_k_by_rows`
    #[test]
    #[ignore = "measures, and writes 100 MB into the temporary folder"]
    fn eight_k_by_rows() {
        let _com = ComGuard::multithreaded();
        let dir = scratch("eight-k");
        let (width, height, strip) = (7680u32, 4320u32, 32u32);
        let before = working_set().0;
        for (format, name, quality) in [(Format::Png, "8k.png", 0.0), (Format::Jpeg, "8k.jpg", 0.97)] {
            let target = dir.join(name);
            let started = std::time::Instant::now();
            let mut writer = RowWriter::create(&target, format, width, height, quality).unwrap();
            // Rows that cost little to make and are not flat: the encoder is what is timed.
            let mut band = vec![0u8; (width * strip * 3) as usize];
            let mut sent = 0;
            while sent < height {
                let rows = strip.min(height - sent);
                for (index, byte) in band.iter_mut().enumerate().take((width * rows * 3) as usize) {
                    *byte = ((index as u32).wrapping_mul(2_654_435_761) >> 20).wrapping_add(sent) as u8 & 0xf8 | (index % 7) as u8;
                }
                writer.rows(&band[..(width * rows * 3) as usize]).unwrap();
                sent += rows;
            }
            writer.finish().unwrap();
            let (now, peak) = working_set();
            println!(
                "{name}: {:.2} s, file {:.1} MB, working set {:.1} MB now, peak {:.1} MB (before {:.1} MB)",
                started.elapsed().as_secs_f64(),
                std::fs::metadata(&target).unwrap().len() as f64 / 1_048_576.0,
                now as f64 / 1_048_576.0,
                peak as f64 / 1_048_576.0,
                before as f64 / 1_048_576.0,
            );
        }
    }
}
