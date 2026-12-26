//! The newest files of a folder, in a panel at its icon in the dock: of Downloads, or of one that the person keeps there.
//!
//! The library module `newest` reads the folder. The page is told the names and kinds of what is in it and never sees a path.
//! It names a file by the number of the list and its place in it, and the picture of a file by a word that means something only
//! for as long as the list is kept. The list goes with the panel.
//!
//! Nothing here logs a name or a path.

use std::collections::HashMap;
use std::hash::{BuildHasher, RandomState};
use std::path::PathBuf;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

use wowos_shell::dock_model::ID_DOWNLOADS;
use wowos_shell::files::FileHit;
use wowos_shell::icons;
use wowos_shell::newest::{self, Newest};
use serde::Serialize;
use serde_json::Value;

use crate::pictures::{Answer, Make, Order, PICTURE, Painter};
use crate::slots::Slots;
use crate::store::lock;
use crate::{drops, finder};

/// The kind of this panel among the panels.
pub const KIND: &str = "newest";
/// The most files that the panel has.
const MOST: usize = 15;
/// How long a click on the icon waits for what is in the folder. The folder is opened instead when it takes longer: it may be
/// on a server that does not answer, and then Windows says so.
const PATIENCE: Duration = Duration::from_millis(800);

/// The threads that read a folder, one for each, with those that have not come back.
static READS: Slots = Slots::new("newest", 4);

/// What the panel's page is told to draw.
#[derive(Serialize)]
struct Request<'a> {
    kind: &'static str,
    /// The name of the folder, as the dock has it.
    name: &'a str,
    /// The number of the list.
    set: u64,
    /// How many files the folder has, with those that are not in the list.
    all: usize,
    files: Vec<Row<'a>>,
}

/// A file as the page has it. Its place in the list is its number.
#[derive(Serialize)]
struct Row<'a> {
    name: &'a str,
    folder: bool,
    /// It would be started if it were opened, so it is shown in its folder.
    runs: bool,
    /// The key of the picture of its kind, and of its own where one can be asked for.
    icon: String,
    picture: Option<String>,
}

struct Kept {
    /// The dock's item that stands for the folder.
    at: String,
    set: u64,
    hits: Vec<FileHit>,
    /// The paths of the files that have a picture, by the word for it.
    pictures: HashMap<String, String>,
    painter: Arc<Painter>,
}

pub struct NewestFiles {
    kept: Mutex<Option<Kept>>,
    last_set: AtomicU64,
    /// Makes the words for the pictures. A file has the same word until it changes, so its picture need not be made again when the
    /// panel opens once more. A page cannot work out the word of a file that it was not told of.
    words: RandomState,
    make: Make,
}

impl Default for NewestFiles {
    fn default() -> Self {
        NewestFiles { kept: Mutex::default(), last_set: AtomicU64::new(0), words: RandomState::new(), make: icons::file_picture }
    }
}

impl NewestFiles {
    /// Keeps the list of the dock's item `at`, which has this name, in place of the last one, and answers what the panel's page is to be
    /// told of it.
    pub fn keep(&self, at: &str, name: &str, newest: Newest) -> Value {
        let set = self.last_set.fetch_add(1, Ordering::Relaxed) + 1;
        let mut pictures = HashMap::new();
        let mut files = Vec::new();
        for file in &newest.files {
            let hit = &file.hit;
            // A folder has the picture of its kind. One of a file that is not on this computer would have to be fetched first.
            let picture = (!hit.folder && file.here).then(|| {
                let word = format!("{:016x}", self.words.hash_one((&hit.path, hit.modified)));
                let key = format!("{PICTURE}{word}");
                pictures.insert(word, hit.path.clone());
                key
            });
            files.push(Row { name: &hit.name, folder: hit.folder, runs: hit.runs, icon: finder::icon_key(hit.folder, &hit.ext), picture });
        }
        let request = serde_json::to_value(Request { kind: KIND, name, set, all: newest.all, files }).unwrap_or_default();
        let hits = newest.files.into_iter().map(|file| file.hit).collect();
        let painter = Painter::new(self.make);
        let old = lock(&self.kept).replace(Kept { at: at.to_owned(), set, hits, pictures, painter });
        if let Some(old) = old {
            old.painter.close();
        }
        request
    }

    /// The panel with this list has gone, and the list goes with it.
    pub fn forget(&self, set: u64) {
        let gone = lock(&self.kept).take_if(|kept| kept.set == set);
        if let Some(gone) = gone {
            gone.painter.close();
        }
    }

    /// The dock's item whose files are in the list. Without a list it is that of Downloads.
    pub fn at(&self) -> String {
        lock(&self.kept).as_ref().map_or_else(|| ID_DOWNLOADS.to_owned(), |kept| kept.at.clone())
    }

    /// The file in this place of the list, if that is the list that is kept.
    pub fn pick(&self, set: u64, row: u64) -> Option<FileHit> {
        let kept = lock(&self.kept);
        kept.as_ref().filter(|kept| kept.set == set)?.hits.get(usize::try_from(row).ok()?).cloned()
    }

    /// Has the picture made that `word` stands for, at most `size` pixels either way.
    pub fn picture(&self, word: &str, size: u32, answer: Answer) {
        let found = lock(&self.kept).as_ref().and_then(|kept| Some((kept.pictures.get(word)?.clone(), kept.painter.clone())));
        match found {
            Some((path, painter)) => painter.order(Order { path, size, answer }),
            None => answer(None),
        }
    }
}

/// What came last into the folder that the dock's item `at` stands for: the one at `path`, or Downloads without one. None when it cannot
/// be told, or not soon enough. Waits, so not on the main thread.
pub fn read(at: &str, path: Option<String>) -> Option<Newest> {
    // Refused while an earlier look at it has not come back: the next one would hang as well.
    let place = READS.take(at).ok()?;
    let (tell, hear) = mpsc::channel();
    let started = thread::Builder::new().name("wowos-newest".into()).spawn(move || {
        let _place = place;
        let folder = path.as_deref().or_else(|| drops::downloads_in_a_test()).map(PathBuf::from).or_else(newest::downloads);
        let _ = tell.send(folder.map(|folder| newest::newest_in(&folder, MOST)));
    });
    if let Err(error) = started {
        log::warn!("newest: no thread to read the folder ({error})");
        return None;
    }
    match hear.recv_timeout(PATIENCE) {
        Ok(Some(Ok(newest))) => return Some(newest),
        Ok(Some(Err(error))) => log::info!("newest: the folder cannot be read ({:?})", error.kind()),
        Ok(None) => log::info!("newest: Windows knows of no such folder"),
        Err(_) => log::info!("newest: the folder has not answered in time"),
    }
    None
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::Receiver;

    use wowos_shell::newest::Newcomer;
    use serde_json::json;

    use super::*;

    fn file(name: &str, here: bool) -> Newcomer {
        let ext = name.rsplit_once('.').map_or("", |(_, ext)| ext).to_owned();
        let hit = FileHit { name: name.into(), path: format!(r"D:\Downloads\{name}"), folder: false, modified: Some(1), runs: ext == "exe", ext };
        Newcomer { hit, here }
    }

    fn folder(name: &str) -> Newcomer {
        let mut folder = file(name, true);
        (folder.hit.folder, folder.hit.ext) = (true, String::new());
        folder
    }

    /// Its pictures are the path and the size as text.
    fn files() -> NewestFiles {
        NewestFiles { make: |path, size| Some(format!("{path} {size}").into_bytes()), ..NewestFiles::default() }
    }

    fn picture(files: &NewestFiles, key: &Value, size: u32) -> Receiver<Option<Vec<u8>>> {
        let (tell, hear) = mpsc::channel();
        let word = key.as_str().and_then(|key| key.strip_prefix(PICTURE)).expect("it has a picture");
        files.picture(word, size, Box::new(move |bytes| drop(tell.send(bytes))));
        hear
    }

    fn soon<T>(hear: &Receiver<T>) -> T {
        hear.recv_timeout(Duration::from_secs(10)).expect("an answer comes")
    }

    #[test]
    fn the_page_is_told_names_and_kinds_and_no_path() {
        let files = files();
        let newest = Newest { files: vec![file("Trip.pdf", true), folder("Photos"), file("setup.exe", true), file("far.png", false)], all: 40 };
        let told = files.keep("downloads", "Downloads", newest);
        assert_eq!((&told["kind"], &told["name"], &told["set"], &told["all"]), (&json!("newest"), &json!("Downloads"), &json!(1), &json!(40)));
        assert!(!told.to_string().contains("D:"), "{told}");
        let kinds: Vec<_> = told["files"].as_array().expect("a list").iter().map(|row| (&row["name"], &row["icon"], &row["folder"], &row["runs"], row["picture"].is_string())).collect();
        assert_eq!(kinds, [
            (&json!("Trip.pdf"), &json!("ext:pdf"), &json!(false), &json!(false), true),
            (&json!("Photos"), &json!("folder"), &json!(true), &json!(false), false),
            (&json!("setup.exe"), &json!("ext:exe"), &json!(false), &json!(true), true),
            // Its contents are not on this computer.
            (&json!("far.png"), &json!("ext:png"), &json!(false), &json!(false), false),
        ]);
    }

    #[test]
    fn a_file_is_known_by_its_place_in_the_list_that_is_kept() {
        let files = files();
        files.keep("downloads", "Downloads", Newest { files: vec![file("a.txt", true)], all: 1 });
        assert_eq!(files.pick(1, 0).map(|hit| hit.name), Some("a.txt".into()));
        assert_eq!((files.pick(1, 1), files.pick(0, 0), files.pick(1, u64::MAX)), (None, None, None));
        // The next one takes its place, and the panel of the first goes only then.
        files.keep("downloads", "Downloads", Newest { files: vec![file("b.txt", true)], all: 1 });
        files.forget(1);
        assert_eq!((files.pick(1, 0), files.pick(2, 0).map(|hit| hit.name)), (None, Some("b.txt".into())));
        files.forget(2);
        assert_eq!(files.pick(2, 0), None);
    }

    #[test]
    fn what_goes_wrong_is_said_at_the_folder_whose_files_are_listed() {
        let files = files();
        assert_eq!(files.at(), "downloads");
        files.keep("folder:61c440683e7a23dc", "Work", Newest { files: vec![file("a.txt", true)], all: 1 });
        assert_eq!(files.at(), "folder:61c440683e7a23dc");
        files.forget(1);
        assert_eq!(files.at(), "downloads");
    }

    #[test]
    fn a_picture_is_made_for_the_words_of_the_list_and_for_no_other() {
        let files = files();
        let told = files.keep("downloads", "Downloads", Newest { files: vec![file("a.png", true), file("b.png", true)], all: 2 });
        for (row, name) in [(0, "a.png"), (1, "b.png")] {
            let hear = picture(&files, &told["files"][row]["picture"], 80);
            assert_eq!(soon(&hear), Some(format!(r"D:\Downloads\{name} 80").into_bytes()));
        }
        assert_eq!(soon(&picture(&files, &json!("file:0123456789abcdef"), 80)), None);
        assert_eq!(soon(&picture(&files, &json!(r"file:D:\Downloads\a.png"), 80)), None, "a path is not a word");

        // The same file has the same word in the next list, and another one when it has changed.
        let (mut changed, same) = (file("a.png", true), file("b.png", true));
        changed.hit.modified = Some(2);
        let again = files.keep("downloads", "Downloads", Newest { files: vec![changed, same], all: 2 });
        assert_ne!(again["files"][0]["picture"], told["files"][0]["picture"]);
        assert_eq!(again["files"][1]["picture"], told["files"][1]["picture"]);
        files.forget(2);
        assert_eq!(soon(&picture(&files, &again["files"][1]["picture"], 80)), None, "with the list it is gone");
    }

    #[test]
    fn every_picture_of_a_full_list_is_made_and_the_threads_end() {
        let files = files();
        let told = files.keep("downloads", "Downloads", Newest { files: (0..MOST).map(|n| file(&format!("{n}.png"), true)).collect(), all: MOST });
        let painter = lock(&files.kept).as_ref().map(|kept| kept.painter.clone()).expect("the list is kept");
        let hear: Vec<_> = (0..MOST).map(|row| picture(&files, &told["files"][row]["picture"], 64)).collect();
        assert!(painter.threads() <= crate::pictures::PAINTERS);
        assert!(hear.iter().all(|hear| soon(hear).is_some()));
        for _ in 0..200 {
            if painter.threads() == 0 {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("a thread is still there");
    }
}
