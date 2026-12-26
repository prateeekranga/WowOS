//! What is in a file, as far as it can be shown without the app it belongs to, and what else is known of it: for Quick Preview.
//!
//! Nothing here changes a file, and none is kept open. It may lie on a server that does not answer, so all of this is for a thread
//! that nobody waits for without a limit.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::windows::fs::MetadataExt;
use std::time::{Duration, Instant};

use serde::Serialize;
use windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL};
use windows::Win32::UI::Shell::{
    ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_FRIENDLYAPPNAME, AssocQueryStringW, SHFILEINFOW, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SIIGBF_THUMBNAILONLY,
};
use windows::core::{HSTRING, PWSTR};

use crate::imaging::{self, Format, Image};
use crate::util::from_wide;
use crate::{files, icons};

/// How something is shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    Folder,
    /// Windows makes a picture of it, as large as it is shown and no larger.
    Picture,
    /// A picture that the web engine draws from the file itself, because it moves or is made of lines.
    Drawing,
    Video,
    Sound,
    Pdf,
    Text,
    /// Only its icon and what is known of it.
    Other,
}

/// What is known of something without looking at what is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct About {
    pub kind: Kind,
    /// What Windows calls files of this kind.
    pub type_name: String,
    /// Bytes. None for a folder.
    pub size: Option<u64>,
    /// When it last changed, seconds since 1 January 1970.
    pub modified: Option<i64>,
    /// How many things there are in a folder. None when there are too many to count while someone waits.
    pub items: Option<usize>,
    /// What is in it is on this computer, and need not be fetched first.
    pub here: bool,
}

/// The beginning of a text.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Text {
    pub text: String,
    /// The file goes on after it.
    pub more: bool,
}

/// A picture of what is in a file.
pub struct Picture {
    pub bytes: Vec<u8>,
    pub mime: &'static str,
    pub width: u32,
    pub height: u32,
}

/// How long the things in a folder are counted.
const COUNTING: Duration = Duration::from_millis(150);
/// Of a file whose kind says nothing, this much is read to see whether it is a text.
const TASTE: usize = 8 * 1024;

/// The kinds that are not told from what is in the file, and what the web engine is to take them for.
const PICTURES: [&str; 26] = [
    "jpg", "jpeg", "jpe", "jfif", "png", "bmp", "dib", "tif", "tiff", "ico", "cur", "heic", "heif", "hif", "jxr", "wdp", "dds", "cr2", "cr3", "nef", "arw", "dng", "orf",
    "rw2", "raf", "pef",
];
const DRAWINGS: [(&str, &str); 5] =
    [("gif", "image/gif"), ("webp", "image/webp"), ("avif", "image/avif"), ("apng", "image/apng"), ("svg", "image/svg+xml")];
const VIDEOS: [(&str, &str); 6] =
    [("mp4", "video/mp4"), ("m4v", "video/mp4"), ("mov", "video/mp4"), ("webm", "video/webm"), ("mkv", "video/x-matroska"), ("3gp", "video/3gpp")];
const SOUNDS: [(&str, &str); 9] = [
    ("mp3", "audio/mpeg"), ("m4a", "audio/mp4"), ("aac", "audio/aac"), ("wav", "audio/wav"), ("flac", "audio/flac"), ("ogg", "audio/ogg"), ("oga", "audio/ogg"),
    ("opus", "audio/ogg"), ("weba", "audio/webm"),
];
const PDF: (&str, &str) = ("pdf", "application/pdf");
/// These are written in letters, but not for people.
const NOT_TO_READ: [&str; 5] = ["rtf", "ps", "eps", "dxf", "obj"];

/// The kind of a file as far as its extension says it (lower case, without the dot), and what the web engine is to take it for if it is
/// given the file as it is.
pub fn kind_by_name(extension: &str) -> Option<(Kind, Option<&'static str>)> {
    let among = |list: &[(&str, &'static str)]| list.iter().find(|(known, _)| *known == extension).map(|(_, mime)| Some(*mime));
    if PICTURES.contains(&extension) {
        return Some((Kind::Picture, None));
    }
    if NOT_TO_READ.contains(&extension) {
        return Some((Kind::Other, None));
    }
    [(Kind::Drawing, &DRAWINGS[..]), (Kind::Video, &VIDEOS[..]), (Kind::Sound, &SOUNDS[..]), (Kind::Pdf, &[PDF][..])]
        .into_iter()
        .find_map(|(kind, list)| Some((kind, among(list)?)))
}

/// What is known of the thing at `path`. Reads the beginning of a file whose extension does not say what it is. Needs COM on the calling thread.
pub fn about(path: &str, folder: bool) -> io::Result<About> {
    let about = fs::metadata(path)?;
    let extension = files::extension_of_path(path);
    let here = !files::is_elsewhere(about.file_attributes());
    let kind = if folder {
        Kind::Folder
    } else if let Some((kind, _)) = kind_by_name(&extension) {
        kind
    } else if here && text(path, TASTE)?.is_some() {
        Kind::Text
    } else {
        Kind::Other
    };
    Ok(About {
        kind,
        type_name: type_name(&extension, folder),
        size: (!folder).then_some(about.len()),
        modified: about.modified().ok().map(unix_time),
        items: if folder { count(path) } else { None },
        here,
    })
}

fn unix_time(time: std::time::SystemTime) -> i64 {
    match time.duration_since(std::time::UNIX_EPOCH) {
        Ok(after) => after.as_secs() as i64,
        Err(before) => -(before.duration().as_secs() as i64),
    }
}

/// How many things a folder has, as its own window would show them.
fn count(path: &str) -> Option<usize> {
    let until = Instant::now() + COUNTING;
    let mut count = 0;
    for entry in fs::read_dir(path).ok()?.flatten() {
        let shown = entry.metadata().is_ok_and(|about| !files::is_leftover(&entry.file_name().to_string_lossy(), about.file_attributes()));
        count += usize::from(shown);
        if Instant::now() > until {
            return None;
        }
    }
    Some(count)
}

/// What Windows calls files with this extension, or a folder. No file is looked for: Windows is asked about a made-up name.
/// Needs COM on the calling thread: without it the shell borrows that of another thread, and falls when the other one gives it back.
fn type_name(extension: &str, folder: bool) -> String {
    let (name, attributes) = if folder { ("x".into(), FILE_ATTRIBUTE_DIRECTORY) } else { (format!("x.{extension}"), FILE_ATTRIBUTE_NORMAL) };
    let mut info = SHFILEINFOW::default();
    // SAFETY: the name lives past the call, and the structure is as large as is said.
    let done = unsafe {
        SHGetFileInfoW(&HSTRING::from(name), attributes, Some(&mut info), size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES)
    };
    if done == 0 { String::new() } else { from_wide(&info.szTypeName) }
}

/// The name of the app that opens files with this extension (lower case, without the dot). None when Windows would ask which one.
/// Needs COM on the calling thread, as `type_name` does.
pub fn app_for(extension: &str) -> Option<String> {
    if extension.is_empty() {
        return None;
    }
    let mut name = [0u16; 260];
    let mut length = name.len() as u32;
    let kind = HSTRING::from(format!(".{extension}"));
    // SAFETY: the strings outlive the call, and the buffer is as long as is said.
    let asked = unsafe { AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_FRIENDLYAPPNAME, &kind, None, Some(PWSTR(name.as_mut_ptr())), &mut length) };
    asked.is_ok().then(|| from_wide(&name)).filter(|name| !name.is_empty())
}

/// The beginning of the file at `path`, up to so many bytes, if it is a text.
pub fn text(path: &str, most: usize) -> io::Result<Option<Text>> {
    let mut bytes = Vec::with_capacity(most.min(64 * 1024));
    File::open(path)?.take(most as u64 + 1).read_to_end(&mut bytes)?;
    let more = bytes.len() > most;
    bytes.truncate(most);
    Ok(decode(&bytes, more).map(|text| Text { text, more }))
}

/// The bytes as text, or None when they are something else. `cut`: the last character may be in pieces.
fn decode(bytes: &[u8], cut: bool) -> Option<String> {
    let text = match bytes {
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(whole(rest, cut)).into_owned(),
        [0xFF, 0xFE, rest @ ..] => from_utf16(rest, u16::from_le_bytes),
        [0xFE, 0xFF, rest @ ..] => from_utf16(rest, u16::from_be_bytes),
        _ if is_utf16_without_a_mark(bytes) => from_utf16(bytes, u16::from_le_bytes),
        _ if is_binary(bytes) => return None,
        _ => match std::str::from_utf8(whole(bytes, cut)) {
            Ok(text) => text.to_owned(),
            // From before everything was UTF-8: in the letters of the person's own language.
            Err(_) => from_windows(bytes),
        },
    };
    let lines = text.replace("\r\n", "\n").replace('\r', "\n");
    Some(lines.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect())
}

/// Without the pieces of a last character that was cut through.
fn whole(bytes: &[u8], cut: bool) -> &[u8] {
    match std::str::from_utf8(bytes) {
        Err(error) if cut && error.error_len().is_none() => &bytes[..error.valid_up_to()],
        _ => bytes,
    }
}

fn from_utf16(bytes: &[u8], unit: fn([u8; 2]) -> u16) -> String {
    let units = bytes.chunks_exact(2).map(|pair| unit([pair[0], pair[1]]));
    char::decode_utf16(units).map(|unit| unit.unwrap_or(char::REPLACEMENT_CHARACTER)).collect()
}

/// Whether nearly every second byte is nothing, as in a text of Latin letters in two bytes each.
fn is_utf16_without_a_mark(bytes: &[u8]) -> bool {
    let pairs = bytes.len() / 2;
    let empty = |at: usize| bytes.iter().skip(at).step_by(2).filter(|byte| **byte == 0).count();
    pairs >= 4 && empty(1) * 10 >= pairs * 9 && empty(0) * 50 <= pairs
}

/// Whether there is something in it that no text has. A log may have a few of the characters that colour a terminal.
fn is_binary(bytes: &[u8]) -> bool {
    let odd = bytes.iter().filter(|byte| matches!(byte, 0x01..=0x08 | 0x0E..=0x1A | 0x1C..=0x1F | 0x7F)).count();
    bytes.contains(&0) || odd * 100 > bytes.len()
}

fn from_windows(bytes: &[u8]) -> String {
    // SAFETY: plain calls; the second is given room for as many characters as the first has counted.
    unsafe {
        let mut wide = vec![0u16; usize::try_from(MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None)).unwrap_or(0)];
        let length = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut wide));
        String::from_utf16_lossy(&wide[..usize::try_from(length).unwrap_or(0).min(wide.len())])
    }
}

/// The picture that Windows makes of what is in a file, at most `size` pixels either way and never larger than it is in the file. None for
/// kinds that Windows has no picture of. Needs COM on this thread.
pub fn picture(path: &str, size: u32) -> Option<Picture> {
    let image = icons::shell_picture(path, size.clamp(16, 2560), SIIGBF_THUMBNAILONLY).ok()?;
    // A photograph is a fifth of the size and made in a fifth of the time that way.
    let (format, mime) = if is_opaque(&image) { (Format::Jpeg, "image/jpeg") } else { (Format::Png, "image/png") };
    Some(Picture { bytes: imaging::encode(&image, true, format).ok()?, mime, width: image.width, height: image.height })
}

fn is_opaque(image: &Image) -> bool {
    image.bgra.chunks_exact(4).all(|pixel| pixel[3] == u8::MAX)
}

/// How large the picture in a file is, in its own pixels. `shown` is how large Windows drew it: a photograph taken with the camera held
/// upright lies on its side in the file.
pub fn dimensions(path: &str, shown: (u32, u32)) -> Option<(u32, u32)> {
    let (width, height) = imaging::dimensions(path).ok()?;
    let turned = (width > height) != (shown.0 > shown.1) && width != height && shown.0 != shown.1;
    Some(if turned { (height, width) } else { (width, height) })
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;
    use crate::com::ComGuard;

    /// A folder of the test's own, gone when the test is over.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("wowos-contents-{}-{name}", std::process::id()));
            fs::create_dir_all(&path).expect("the folder is made");
            Folder(path)
        }

        fn file(&self, name: &str, contents: impl AsRef<[u8]>) -> String {
            let path = self.0.join(name);
            fs::write(&path, contents).expect("the file is written");
            path.to_string_lossy().into_owned()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn a_kind_is_known_by_its_name_where_that_says_it() {
        assert_eq!(kind_by_name("jpg"), Some((Kind::Picture, None)));
        assert_eq!(kind_by_name("svg"), Some((Kind::Drawing, Some("image/svg+xml"))));
        assert_eq!(kind_by_name("mov"), Some((Kind::Video, Some("video/mp4"))));
        assert_eq!(kind_by_name("mp3"), Some((Kind::Sound, Some("audio/mpeg"))));
        assert_eq!(kind_by_name("pdf"), Some((Kind::Pdf, Some("application/pdf"))));
        // What is in the file says it.
        for unknown in ["txt", "rs", "", "docx", "html"] {
            assert_eq!(kind_by_name(unknown), None);
        }
        let names: Vec<&str> = PICTURES.into_iter().chain(NOT_TO_READ).chain([&DRAWINGS[..], &VIDEOS, &SOUNDS, &[PDF]].concat().iter().map(|(name, _)| *name)).collect();
        for (at, name) in names.iter().enumerate() {
            assert!(name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()) && !names[..at].contains(name), "{name}");
        }
    }

    #[test]
    fn a_text_is_read_in_whatever_it_was_written() {
        let read = |bytes: &[u8]| decode(bytes, false);
        assert_eq!(read("Grüße, नमस्ते\r\nsecond\rthird\n".as_bytes()), Some("Grüße, नमस्ते\nsecond\nthird\n".into()));
        assert_eq!(read(b"\xEF\xBB\xBFwith a mark"), Some("with a mark".into()));
        let two = |text: &str, unit: fn(u16) -> [u8; 2]| text.encode_utf16().flat_map(unit).collect::<Vec<u8>>();
        assert_eq!(read(&[b"\xFF\xFE".to_vec(), two("Grüße 😀", u16::to_le_bytes)].concat()), Some("Grüße 😀".into()));
        assert_eq!(read(&[b"\xFE\xFF".to_vec(), two("Grüße 😀", u16::to_be_bytes)].concat()), Some("Grüße 😀".into()));
        assert_eq!(read(&two("no mark at all", u16::to_le_bytes)), Some("no mark at all".into()));
        // In the letters of a language from before that, which are those of this computer.
        assert!(read(b"caf\xE9 au lait").is_some_and(|text| text.starts_with("caf") && text.ends_with(" au lait")));
        assert_eq!(read(b""), Some(String::new()));
        // What colours a terminal is left out, and is no reason not to show a log.
        let log = format!("{}\x1b[32mdone\x1b[0m", "a line of the log\n".repeat(20));
        assert!(read(log.as_bytes()).is_some_and(|text| text.ends_with("[32mdone[0m")));
    }

    #[test]
    fn a_character_that_was_cut_through_is_left_out() {
        let bytes = "abc😀".as_bytes();
        assert_eq!(decode(&bytes[..5], true), Some("abc".into()));
        assert_eq!(decode(bytes, true), Some("abc😀".into()));
        // At the end of the file it is no character that was cut.
        assert!(decode(&bytes[..5], false).is_some_and(|text| text.starts_with("abc") && text.len() > 3));
    }

    #[test]
    fn what_is_no_text_is_not_shown_as_one() {
        for bytes in [&b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR"[..], b"PK\x03\x04\x14\0\x06\0", b"MZ\x90\0\x03\0\0\0", b"\x01\x02\x03\x04 with letters"] {
            assert_eq!(decode(bytes, false), None, "{bytes:?}");
        }
    }

    #[test]
    fn the_app_for_a_kind_is_named_where_there_is_one() {
        let _com = ComGuard::apartment();
        // Whatever opens them here, every Windows has something for these.
        assert!(app_for("txt").is_some_and(|name| !name.contains('\0')));
        for none in ["", "wowos-knows-no-such-kind"] {
            assert_eq!(app_for(none), None, "{none:?}");
        }
    }

    #[test]
    fn what_is_known_of_a_file_and_of_a_folder() {
        let _com = ComGuard::apartment();
        let folder = Folder::new("about");
        let text = about(&folder.file("notes", "some words"), false).expect("it is there");
        assert_eq!((text.kind, text.size, text.items, text.here), (Kind::Text, Some(10), None, true));
        assert!(text.modified.is_some_and(|at| at > 1_750_000_000));
        assert_eq!(about(&folder.file("data.unknownkind", [0, 1, 2, 3]), false).expect("it is there").kind, Kind::Other);
        // Its name says it, whatever is in it.
        assert_eq!(about(&folder.file("empty.PDF", ""), false).expect("it is there").kind, Kind::Pdf);
        folder.file("desktop.ini", "");
        fs::create_dir(folder.0.join("inside")).expect("the folder is made");
        let all = about(&folder.0.to_string_lossy(), true).expect("it is there");
        assert_eq!((all.kind, all.size, all.items), (Kind::Folder, None, Some(4)), "three files and a folder, without the one that Windows keeps there");
        assert!(about(&folder.0.join("gone.txt").to_string_lossy(), false).is_err());
    }

    #[test]
    fn only_the_beginning_of_a_long_text_is_read() {
        let folder = Folder::new("long");
        let long = folder.file("long.txt", "0123456789".repeat(100));
        let read = text(&long, 25).expect("it is there").expect("it is a text");
        assert_eq!((read.text.as_str(), read.more), ("0123456789012345678901234", true));
        let whole = text(&long, 1000).expect("it is there").expect("it is a text");
        assert_eq!((whole.text.len(), whole.more), (1000, false));
    }

    #[test]
    fn windows_has_a_name_for_a_kind() {
        let _com = ComGuard::apartment();
        // In the language of this computer.
        assert!(!type_name("txt", false).is_empty() && !type_name("", true).is_empty());
        assert_ne!(type_name("txt", false), type_name("", true));
    }

    #[test]
    #[ignore = "asks Windows for pictures, and prints how long that takes"]
    fn live_a_picture_is_as_large_as_asked_for_and_no_larger_than_the_file() {
        let _com = ComGuard::apartment();
        let folder = Folder::new("pictures");
        let mut noisy = Image::new(4000, 3000);
        for (at, pixel) in noisy.bgra.chunks_exact_mut(4).enumerate() {
            pixel.copy_from_slice(&[(at % 251) as u8, (at / 4000 % 253) as u8, (at / 7 % 255) as u8, 255]);
        }
        let of = |name: &str, image: &Image, format| folder.file(name, imaging::encode(image, true, format).expect("it is encoded"));
        let photo = of("photo.jpg", &noisy, Format::Jpeg);
        let upright = of("upright.png", &Image::filled(200, 400, (200, 60, 40)), Format::Png);
        let tiny = of("tiny.png", &Image::filled(40, 20, (10, 90, 200)), Format::Png);
        for (path, size, expected) in [(&photo, 1600, (1600, 1200)), (&photo, 2560, (2560, 1920)), (&upright, 1600, (200, 400)), (&upright, 300, (150, 300)), (&tiny, 1600, (40, 20))] {
            let start = Instant::now();
            let picture = picture(path, size).expect("Windows makes one");
            println!("{expected:?}: {:?}, {} KB of {}", start.elapsed(), picture.bytes.len() / 1024, picture.mime);
            assert!(picture.width.abs_diff(expected.0) <= 1 && picture.height.abs_diff(expected.1) <= 1, "{} by {}", picture.width, picture.height);
        }
        assert_eq!(dimensions(&photo, (1600, 1200)), Some((4000, 3000)));
        assert_eq!(dimensions(&photo, (1200, 1600)), Some((3000, 4000)), "one that Windows has turned");
        assert_eq!(dimensions(&tiny, (40, 20)), Some((40, 20)));
        assert!(picture(&folder.file("words.txt", "words"), 400).is_none());
    }
}
