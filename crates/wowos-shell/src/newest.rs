//! What came into a folder last, for the list that opens at the icon of Downloads.
//!
//! The folder itself is read and not the index of Windows Search, because a file has to be in the list as soon as it has
//! arrived. Someone may keep the folder on a server, and then reading takes as long as that takes to answer: this is called
//! on a thread that nobody waits for without a limit.

use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::{fs, io};

use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

use crate::files::{self, FileHit};

const ATTRIBUTE_FOLDER: u32 = 0x10;

/// A file or a folder that is in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Newcomer {
    pub hit: FileHit,
    /// Whether what is in it is on this computer. Making a picture of a file that is not would fetch it.
    pub here: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Newest {
    /// The one that came last is the first.
    pub files: Vec<Newcomer>,
    /// How many there are in the folder, with these.
    pub all: usize,
}

/// Where the person has their Downloads.
pub fn downloads() -> Option<PathBuf> {
    // SAFETY: a plain call; the text it gives us is ours to free, and is copied before that.
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None).ok()?;
        let text = path.to_string();
        CoTaskMemFree(Some(path.0.cast_const().cast()));
        text.ok().filter(|text| !text.is_empty()).map(PathBuf::from)
    }
}

/// The `most` items that came into `folder` last. Hidden ones, those of the system and leftovers do not count, nor do downloads
/// that have not finished.
pub fn newest_in(folder: &Path, most: usize) -> io::Result<Newest> {
    let mut found = Vec::new();
    for entry in fs::read_dir(folder)?.flatten() {
        // Known from reading the folder: no file is opened for it. One that has gone meanwhile is left out, and so is one with a
        // name that is not text, because nothing could be handed to Windows for it.
        let (Ok(about), Ok(path)) = (entry.metadata(), entry.path().into_os_string().into_string()) else { continue };
        let name = entry.file_name().to_string_lossy().into_owned();
        if !files::is_leftover(&name, about.file_attributes()) {
            // What was copied or unpacked keeps its old date, but it was made here when it came.
            let came = about.creation_time().max(about.last_write_time());
            found.push((came, name, path, about.last_write_time(), about.file_attributes()));
        }
    }
    let all = found.len();
    found.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.1.cmp(&b.1)));
    found.truncate(most);
    let newcomer = |(_, name, path, written, attributes): (u64, String, String, u64, u32)| Newcomer {
        hit: files::hit(name, path, attributes & ATTRIBUTE_FOLDER != 0, Some(unix_time(written))),
        here: !files::is_elsewhere(attributes),
    };
    Ok(Newest { files: found.into_iter().map(newcomer).collect(), all })
}

/// Seconds since 1 January 1970 from Windows' own count, tenths of a microsecond since 1601.
fn unix_time(windows: u64) -> i64 {
    (windows / 10_000_000) as i64 - 11_644_473_600
}

#[cfg(test)]
mod tests {
    use std::fs::{File, FileTimes};
    use std::os::windows::fs::FileTimesExt;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};

    use super::*;

    /// A folder of the test's own, gone when the test is over.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Folder {
            let path = std::env::temp_dir().join(format!("wowos-newest-{}-{name}", std::process::id()));
            fs::create_dir_all(&path).expect("the folder is made");
            Folder(path)
        }

        /// A file that was made and written so many seconds after a day in 2025.
        fn file(&self, name: &str, made: u64, written: u64) {
            let file = File::create(self.0.join(name)).expect("the file is made");
            file.set_times(FileTimes::new().set_created(at(made)).set_modified(at(written))).expect("the times are set");
        }

        fn names(&self, most: usize) -> (Vec<String>, usize) {
            let newest = newest_in(&self.0, most).expect("the folder is read");
            (newest.files.into_iter().map(|file| file.hit.name).collect(), newest.all)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    const DAY: u64 = 1_750_000_000;

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(DAY + seconds)
    }

    #[test]
    fn what_came_last_is_first() {
        let folder = Folder::new("order");
        folder.file("first.txt", 10, 10);
        folder.file("second.pdf", 20, 20);
        // Written long ago somewhere else, and unpacked here only now.
        folder.file("unpacked.png", 40, 1);
        // Made here before, and written to since.
        folder.file("written again.docx", 5, 30);
        assert_eq!(folder.names(10), (vec!["unpacked.png".into(), "written again.docx".into(), "second.pdf".into(), "first.txt".into()], 4));
        assert_eq!(folder.names(2), (vec!["unpacked.png".into(), "written again.docx".into()], 4), "all of them are counted");
        assert_eq!(folder.names(0).1, 4);
    }

    #[test]
    fn those_of_the_same_moment_are_in_the_order_of_their_names() {
        let folder = Folder::new("same");
        for name in ["b.txt", "c.txt", "a.txt"] {
            folder.file(name, 7, 7);
        }
        assert_eq!(folder.names(10).0, ["a.txt", "b.txt", "c.txt"]);
    }

    #[test]
    fn leftovers_and_unfinished_downloads_are_not_in_it() {
        let folder = Folder::new("leftovers");
        for name in ["desktop.ini", "film.mp4.crdownload", "x7Gh2.part", "~$letter.docx", "Thumbs.db", "letter.docx", "part.txt"] {
            folder.file(name, 1, 1);
        }
        assert_eq!(folder.names(10), (vec!["letter.docx".into(), "part.txt".into()], 2));
    }

    #[test]
    fn a_folder_with_a_name_that_search_leaves_out_is_in_it() {
        // Search leaves out what is in folders like these. Here the item itself lies in the person's own folder.
        let folder = Folder::new("names");
        for name in ["Windows", ".config"] {
            fs::create_dir(folder.0.join(name)).expect("the folder is made");
        }
        let mut names = folder.names(10).0;
        names.sort();
        assert_eq!(names, [".config", "Windows"]);
    }

    #[test]
    fn an_item_is_known_by_its_path_and_its_kind() {
        let folder = Folder::new("kinds");
        folder.file("Setup.EXE", 3, 3);
        folder.file("notes", 2, 2);
        fs::create_dir(folder.0.join("Trip")).expect("the folder is made");
        let newest = newest_in(&folder.0, 10).expect("the folder is read");
        // The folder was made only now, so it comes first.
        let [trip, setup, notes] = &newest.files[..] else { panic!("{} items", newest.files.len()) };
        assert_eq!((trip.hit.name.as_str(), trip.hit.folder, trip.hit.ext.as_str(), trip.hit.runs), ("Trip", true, "", false));
        assert_eq!((setup.hit.folder, setup.hit.ext.as_str(), setup.hit.runs, setup.here), (false, "exe", true, true));
        assert_eq!(setup.hit.path, folder.0.join("Setup.EXE").to_string_lossy());
        assert_eq!((notes.hit.ext.as_str(), notes.hit.runs, notes.hit.modified), ("", false, Some(DAY as i64 + 2)));
    }

    #[test]
    fn an_empty_folder_has_nothing_and_one_that_is_not_there_is_an_error() {
        let folder = Folder::new("empty");
        assert_eq!(newest_in(&folder.0, 10).expect("the folder is read"), Newest::default());
        assert!(newest_in(&folder.0.join("gone"), 10).is_err());
    }

    /// Many people never tidy the folder, and a click on its icon waits for this.
    #[test]
    #[ignore = "makes 5,000 files"]
    fn live_a_large_folder_is_read_soon() {
        let folder = Folder::new("large");
        for number in 0..5_000 {
            File::create(folder.0.join(format!("a file with a name of the usual length {number}.pdf"))).expect("the file is made");
        }
        let took: Vec<_> = (0..5)
            .map(|_| {
                let start = std::time::Instant::now();
                assert_eq!(folder.names(15).1, 5_000);
                start.elapsed()
            })
            .collect();
        println!("5,000 files: {took:?}");
        assert!(took.iter().all(|took| *took < Duration::from_millis(400)), "{took:?}");
    }

    #[test]
    fn windows_knows_where_the_downloads_are() {
        let folder = downloads().expect("there is such a folder");
        assert!(folder.is_absolute());
    }
}
