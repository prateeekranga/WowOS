//! A look at the file that Search has in its list, for the pane beside the list.
//!
//! The page names the file by the number of the set that Search was told of and its row in it, and never sends a path. What it is told
//! of the file is what Quick Preview shows without opening it: what Windows calls its kind, how large it is and when it changed, how many
//! things a folder has, how large a picture is in its own pixels, the beginning of a text, and the app that opens it. A picture of the
//! file is asked for by a word that means something only while Search is shown.
//!
//! Nothing is read from a place that may not answer (a server) or from a file whose contents are only in the cloud. At most two files
//! are looked at at a time, each on a thread of its own, so that an arrow key held down over the rows cannot pile up reads.

use std::sync::Arc;

use wowos_shell::contents::{self, Kind};
use wowos_shell::files::FileHit;
use wowos_shell::{imaging, places};
use serde::Serialize;
use tauri::{State, WebviewWindow};

use crate::commands::{blocking, note_thread};
use crate::finder;
use crate::pictures::Pictures;
use crate::slots::Slots;
use crate::store::Shared;

/// How much of a text the pane shows: its first lines.
const MOST_TEXT: usize = 8 * 1024;
/// The label of the only window that may ask.
const ASKER: &str = "search";

/// Whether the window with this label may ask: Search's, which is the only page that has a pane for a file.
fn may_ask(label: &str) -> bool {
    label == ASKER
}

/// The looks that are under way, by file.
static LOOKS: Slots = Slots::new("peek", 2);

/// What Search's pane is told of a file. The fields are those of what Quick Preview shows, and a field that does not apply is null.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Peek {
    /// What Windows calls files of this kind.
    pub type_name: String,
    pub size: Option<u64>,
    /// Seconds since 1 January 1970.
    pub modified: Option<i64>,
    /// How many things a folder has, when they could be counted while someone waits.
    pub items: Option<usize>,
    /// How large the picture in a file is, in its own pixels.
    pub pixels: Option<(u32, u32)>,
    /// What is in it is on this computer. False for a file on a server or in the cloud, of which nothing is read.
    pub here: bool,
    /// The beginning of a text.
    pub text: Option<String>,
    /// The text goes on after what is shown.
    pub more: bool,
    /// `file:<word>`, by which Windows' picture of the file is asked for; null where there may be none.
    pub picture: Option<String>,
    /// The name of the app that opens it, where it is known and opening would not run it.
    pub app: Option<String>,
}

/// Why there is no look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Why {
    /// Not the set that is kept, or not a row of it.
    Stale,
    /// Finding files is off.
    Off,
    /// The file is not there any more.
    Gone,
    Failed,
}

impl Why {
    /// The word the page is answered with.
    pub fn word(self) -> &'static str {
        match self {
            Why::Stale => "stale",
            Why::Off => "off",
            Why::Gone => "gone",
            Why::Failed => "failed",
        }
    }
}

/// Looks at the file `hit`. `word` makes the key of its picture, which is asked for only for what Windows may draw a picture of. Reads
/// the file, so not on a thread that must not wait. Needs COM for the app and the picture's size, which the caller's thread has set up.
pub fn look(hit: &FileHit, word: impl FnOnce() -> String) -> Result<Peek, Why> {
    // A server may stop answering for minutes, and the cloud has to be fetched first: neither is touched by a look that is made on a rest of
    // an arrow key.
    if places::remote_place(&hit.path).is_some() {
        return Ok(Peek::default());
    }
    let about = match contents::about(&hit.path, hit.folder) {
        Ok(about) => about,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Err(Why::Gone),
        Err(_) => return Err(Why::Failed),
    };
    let mut peek = Peek {
        type_name: about.type_name.clone(),
        size: about.size,
        modified: about.modified,
        items: about.items,
        here: about.here,
        ..Peek::default()
    };
    if !about.here {
        return Ok(peek);
    }
    match about.kind {
        Kind::Folder => {}
        Kind::Text => {
            if let Some(text) = contents::text(&hit.path, MOST_TEXT).ok().flatten() {
                (peek.text, peek.more) = (Some(text.text), text.more);
            }
        }
        kind => {
            peek.picture = Some(word());
            if kind == Kind::Picture {
                peek.pixels = imaging::dimensions(&hit.path).ok();
            }
        }
    }
    if !hit.folder && !hit.runs {
        peek.app = contents::app_for(&hit.ext);
    }
    Ok(peek)
}

/// The look of `hit` as `peek_file` gives it: through [`look`], with the word for the picture kept by `pictures` for the set `set`.
fn look_at(pictures: &Pictures, set: u64, hit: &FileHit) -> Result<Peek, Why> {
    let _com = wowos_shell::com::ComGuard::apartment();
    // Held for the time of the look, and by file, so that the same file is not looked at twice at once.
    let _place = LOOKS.take(&hit.path).map_err(|_| Why::Failed)?;
    look(hit, || pictures.keep(set, &hit.path, hit.modified))
}

/// What Search's pane is told of the file at row `row` of the set `set`. Only Search may ask. Rejects `stale` (not the kept set, or not a
/// row of it), `off`, `gone` (the file is not there any more) and `failed`.
#[tauri::command]
pub async fn peek_file(window: WebviewWindow, shared: State<'_, Arc<Shared>>, set: f64, row: f64) -> Result<Peek, &'static str> {
    if !may_ask(window.label()) {
        return Err("search only");
    }
    let shared: Arc<Shared> = shared.inner().clone();
    let (Some(set), Some(row)) = (finder::whole(set), finder::whole(row)) else { return Err(Why::Stale.word()) };
    if !shared.files_on() {
        shared.finder.drop_set();
        return Err(Why::Off.word());
    }
    let Some(hit) = shared.finder.pick(set, row) else { return Err(Why::Stale.word()) };
    let answer = blocking(move || {
        note_thread("peek_file");
        look_at(&shared.pictures, set, &hit)
    })
    .await;
    match answer {
        Ok(Ok(peek)) => Ok(peek),
        Ok(Err(why)) => Err(why.word()),
        Err(_) => Err(Why::Failed.word()),
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    /// A folder of this test's own in the temporary folder, empty.
    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("wowos-peek-test-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn hit_of(path: &std::path::Path, folder: bool) -> FileHit {
        wowos_shell::files::hit_at(&path.to_string_lossy(), folder)
    }

    #[test]
    fn a_text_gives_its_beginning_and_says_that_it_goes_on() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let folder = folder("text");
        let short = folder.join("short.txt");
        std::fs::write(&short, "hello\nthere").unwrap();
        let long = folder.join("long.txt");
        std::fs::write(&long, "x".repeat(MOST_TEXT + 100)).unwrap();
        let peek = look(&hit_of(&short, false), || panic!("a text has no picture")).unwrap();
        assert_eq!((peek.text.as_deref(), peek.more, peek.size, peek.here, peek.picture), (Some("hello\nthere"), false, Some(11), true, None));
        assert!(!peek.type_name.is_empty(), "Windows names the kind");
        assert!(peek.modified.is_some());
        let peek = look(&hit_of(&long, false), || panic!("a text has no picture")).unwrap();
        assert_eq!((peek.text.map(|text| text.len()), peek.more), (Some(MOST_TEXT), true));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_folder_says_how_many_things_it_has_and_nothing_is_read_from_it() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let folder = folder("items");
        for name in ["a.txt", "b.txt", "c.txt"] {
            std::fs::write(folder.join(name), "x").unwrap();
        }
        let peek = look(&hit_of(&folder, true), || panic!("a folder has no word")).unwrap();
        assert_eq!((peek.items, peek.text, peek.size, peek.picture, peek.app), (Some(3), None, None, None, None));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_picture_gets_a_word_and_its_own_size_and_a_file_that_is_gone_is_said_to_be() {
        let _com = wowos_shell::com::ComGuard::apartment();
        let folder = folder("picture");
        // A 3 by 2 picture in the simplest format that Windows reads: a bitmap.
        let mut bitmap = vec![b'B', b'M'];
        let pixels = 3 * 2 * 4u32;
        bitmap.extend((54 + pixels).to_le_bytes());
        bitmap.extend([0, 0, 0, 0]);
        bitmap.extend(54u32.to_le_bytes());
        bitmap.extend(40u32.to_le_bytes());
        bitmap.extend(3i32.to_le_bytes());
        bitmap.extend(2i32.to_le_bytes());
        bitmap.extend([1, 0, 32, 0]);
        bitmap.extend([0u8; 4 + 4 + 4 + 4 + 4 + 4]);
        bitmap.extend(vec![200u8; pixels as usize]);
        let path = folder.join("tiny.bmp");
        std::fs::write(&path, bitmap).unwrap();
        let peek = look(&hit_of(&path, false), || "file:abc".to_owned()).unwrap();
        assert_eq!((peek.picture.as_deref(), peek.pixels, peek.text), (Some("file:abc"), Some((3, 2)), None));
        std::fs::remove_file(&path).unwrap();
        assert_eq!(look(&hit_of(&path, false), || "file:x".to_owned()), Err(Why::Gone));
        let _ = std::fs::remove_dir_all(folder);
    }

    #[test]
    fn a_file_on_a_server_is_not_touched() {
        let hit = wowos_shell::files::hit_at(r"\\server.invalid\share\notes.txt", false);
        // Not read, not asked about: the answer is only that it is not here.
        let peek = look(&hit, || panic!("no picture is asked for")).unwrap();
        assert_eq!(peek, Peek::default());
        assert!(!peek.here);
    }

    #[test]
    fn the_words_the_page_is_answered_with_are_these_four() {
        assert_eq!([Why::Stale, Why::Off, Why::Gone, Why::Failed].map(Why::word), ["stale", "off", "gone", "failed"]);
    }

    #[test]
    fn the_answer_is_written_in_the_names_of_quick_preview() {
        let peek = Peek { type_name: "Text".into(), pixels: Some((4, 3)), here: true, ..Peek::default() };
        let said = serde_json::to_value(peek).unwrap();
        for field in ["typeName", "size", "modified", "items", "pixels", "here", "text", "more", "picture", "app"] {
            assert!(said.get(field).is_some(), "{field}");
        }
        assert_eq!(said.as_object().unwrap().len(), 10);
        assert_eq!(said["pixels"], serde_json::json!([4, 3]));
    }

    #[test]
    fn only_search_may_ask() {
        assert!(may_ask("search"));
        for label in ["settings", "grid", "dock", "bar", "quick", "overview", "Search", ""] {
            assert!(!may_ask(label), "{label}");
        }
    }
}
