//! The pictures of files that a page is told of by a word and never by a path: `http://icon.localhost/file:<word>`.
//!
//! A word means something only for as long as the list it came with is kept, and a page cannot work one out for a file it was not told of.
//! There are two lists whose files have pictures: the newest files of the folder at an icon of the dock (`newest.rs` keeps that one and
//! its words), and the file that Search has in view in its preview pane (kept here, one set at a time, gone when Search is put away).
//! The painter that makes the pictures, on threads that end when there is nothing left to do, is the same for both.
//!
//! Nothing here logs a name or a path.

use std::collections::{HashMap, VecDeque};
use std::hash::{BuildHasher, RandomState};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use wowos_shell::com::ComGuard;
use wowos_shell::icons;

use crate::newest::NewestFiles;
use crate::store::lock;

/// What the key of a file's picture begins with: `http://icon.localhost/file:<word>`.
pub const PICTURE: &str = "file:";
/// How many pictures of a list are made at a time, and how many threads may be making pictures at all. One that Windows never finishes
/// keeps its thread for good.
pub const PAINTERS: usize = 3;
const MOST_PAINTERS: usize = 9;
/// How many files of the set that Search keeps may have a word at once. Search shows one at a time; the rest are what it has shown since
/// it was opened, which an arrow key held down can make many.
const MOST_WORDS: usize = 64;

/// How many threads are making pictures.
static PAINTING: AtomicUsize = AtomicUsize::new(0);

/// Takes the picture that was asked for, as PNG bytes, or nothing when there is none.
pub type Answer = Box<dyn FnOnce(Option<Vec<u8>>) + Send>;
/// Makes the picture of the file at a path, at most so many pixels either way.
pub type Make = fn(&str, u32) -> Option<Vec<u8>>;

pub struct Order {
    pub path: String,
    pub size: u32,
    pub answer: Answer,
}

#[derive(Default)]
struct Orders {
    waiting: VecDeque<Order>,
    threads: usize,
    /// The list has gone, and nobody looks at its pictures any more.
    closed: bool,
}

/// Has the pictures of one list made, on threads that end when there is nothing left to do.
pub struct Painter {
    make: Make,
    orders: Mutex<Orders>,
}

impl Painter {
    pub fn new(make: Make) -> Arc<Painter> {
        Arc::new(Painter { make, orders: Mutex::default() })
    }

    pub fn order(self: &Arc<Self>, order: Order) {
        {
            let mut orders = lock(&self.orders);
            if orders.closed {
                drop(orders);
                return (order.answer)(None);
            }
            orders.waiting.push_back(order);
            if orders.threads >= PAINTERS || PAINTING.load(Ordering::Relaxed) >= MOST_PAINTERS {
                return;
            }
            orders.threads += 1;
        }
        PAINTING.fetch_add(1, Ordering::Relaxed);
        let painter = self.clone();
        let started = thread::Builder::new().name("wowos-pictures".into()).spawn(move || {
            let _com = ComGuard::apartment();
            painter.paint();
            PAINTING.fetch_sub(1, Ordering::Relaxed);
        });
        if let Err(error) = started {
            log::warn!("pictures: no thread for the pictures ({error})");
            PAINTING.fetch_sub(1, Ordering::Relaxed);
            lock(&self.orders).threads -= 1;
        }
    }

    /// Makes one picture after the other until none is waited for.
    fn paint(&self) {
        loop {
            let next = {
                let mut orders = lock(&self.orders);
                let next = orders.waiting.pop_front();
                if next.is_none() {
                    // Said in the same moment, so that an order that comes now starts another thread.
                    orders.threads -= 1;
                }
                next
            };
            let Some(Order { path, size, answer }) = next else { return };
            answer((self.make)(&path, size));
        }
    }

    /// Nobody looks at the pictures any more. Those that are still waited for are answered with nothing.
    pub fn close(&self) {
        let left = {
            let mut orders = lock(&self.orders);
            orders.closed = true;
            std::mem::take(&mut orders.waiting)
        };
        for order in left {
            (order.answer)(None);
        }
    }

    /// How many threads are making pictures for this list now. For the tests.
    #[cfg(test)]
    pub fn threads(&self) -> usize {
        lock(&self.orders).threads
    }
}

/// The set that Search keeps: its number is that of the finder's set whose files these are.
struct Kept {
    set: u64,
    /// The paths of the files that have a picture, by the word for it.
    pictures: HashMap<String, String>,
    painter: Arc<Painter>,
}

/// The words for the pictures of the files that Search shows, and the answer for the words of the newest files as well.
pub struct Pictures {
    kept: Mutex<Option<Kept>>,
    /// Makes the words. A file has the same word until it changes. A page cannot work out the word of a file that it was not told of.
    words: RandomState,
    make: Make,
}

impl Default for Pictures {
    fn default() -> Self {
        Pictures { kept: Mutex::default(), words: RandomState::new(), make: icons::file_picture }
    }
}

impl Pictures {
    /// The key of the picture of a file in the set `set` that Search keeps: `file:<word>`. The set that was kept before, if it is another,
    /// goes with its words. A file has the same word again until it changes.
    pub fn keep(&self, set: u64, path: &str, modified: Option<i64>) -> String {
        let word = format!("{:016x}", self.words.hash_one((path, modified)));
        let mut kept = lock(&self.kept);
        if kept.as_ref().is_none_or(|kept| kept.set != set) {
            if let Some(old) = kept.take() {
                old.painter.close();
            }
            *kept = Some(Kept { set, pictures: HashMap::new(), painter: Painter::new(self.make) });
        }
        if let Some(kept) = kept.as_mut() {
            if kept.pictures.len() >= MOST_WORDS && !kept.pictures.contains_key(&word) {
                kept.pictures.clear();
            }
            kept.pictures.insert(word.clone(), path.to_owned());
        }
        format!("{PICTURE}{word}")
    }

    /// Search has been put away: its set goes, and the pictures that are still waited for are answered with nothing.
    pub fn forget(&self) {
        if let Some(old) = lock(&self.kept).take() {
            old.painter.close();
        }
    }

    /// Whether the word is one of the set that Search keeps, and not one of the newest files: what it answers is not to be kept by the page.
    pub fn is_searchs(&self, word: &str) -> bool {
        lock(&self.kept).as_ref().is_some_and(|kept| kept.pictures.contains_key(word))
    }

    /// Has the picture made that `word` stands for, at most `size` pixels either way: one of the set that Search keeps, or else one of the
    /// newest files. A word that is neither is answered with nothing.
    pub fn picture(&self, newest: &NewestFiles, word: &str, size: u32, answer: Answer) {
        let found = lock(&self.kept).as_ref().and_then(|kept| Some((kept.pictures.get(word)?.clone(), kept.painter.clone())));
        match found {
            Some((path, painter)) => painter.order(Order { path, size, answer }),
            None => newest.picture(word, size, answer),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{self, Receiver};
    use std::time::Duration;

    use super::*;

    fn soon<T>(hear: &Receiver<T>) -> T {
        hear.recv_timeout(Duration::from_secs(10)).expect("an answer comes")
    }

    /// Its pictures are the path and the size as text.
    fn pictures() -> Pictures {
        Pictures { make: |path, size| Some(format!("{path} {size}").into_bytes()), ..Pictures::default() }
    }

    fn ask(pictures: &Pictures, newest: &NewestFiles, key: &str, size: u32) -> Receiver<Option<Vec<u8>>> {
        let (tell, hear) = mpsc::channel();
        let word = key.strip_prefix(PICTURE).expect("it has a picture");
        pictures.picture(newest, word, size, Box::new(move |bytes| drop(tell.send(bytes))));
        hear
    }

    #[test]
    fn the_file_that_search_shows_has_a_picture_by_a_word_and_by_no_path() {
        let (pictures, newest) = (pictures(), NewestFiles::default());
        let key = pictures.keep(7, r"D:\Photos\a.png", Some(5));
        assert!(key.starts_with(PICTURE) && !key.contains("D:") && !key.contains("png"), "{key}");
        assert_eq!(soon(&ask(&pictures, &newest, &key, 200)), Some(r"D:\Photos\a.png 200".to_owned().into_bytes()));
        assert!(pictures.is_searchs(key.strip_prefix(PICTURE).unwrap()));
        // A word that was never given, and a path put where a word is, get nothing.
        assert_eq!(soon(&ask(&pictures, &newest, "file:0123456789abcdef", 200)), None);
        assert_eq!(soon(&ask(&pictures, &newest, r"file:D:\Photos\a.png", 200)), None);
        // The same file has the same word, and another one once it has changed.
        assert_eq!(pictures.keep(7, r"D:\Photos\a.png", Some(5)), key);
        assert_ne!(pictures.keep(7, r"D:\Photos\a.png", Some(6)), key);
    }

    #[test]
    fn a_new_set_takes_the_place_of_the_old_one_and_putting_search_away_ends_it() {
        let (pictures, newest) = (pictures(), NewestFiles::default());
        let first = pictures.keep(1, "a", Some(1));
        let second = pictures.keep(2, "b", Some(1));
        assert_eq!(soon(&ask(&pictures, &newest, &first, 8)), None, "the old set has gone with its words");
        assert!(soon(&ask(&pictures, &newest, &second, 8)).is_some());
        pictures.forget();
        assert_eq!(soon(&ask(&pictures, &newest, &second, 8)), None);
        assert!(!pictures.is_searchs(second.strip_prefix(PICTURE).unwrap()));
        pictures.forget();
    }

    #[test]
    fn the_words_of_a_set_are_not_more_than_the_most_and_the_newest_one_is_always_there() {
        let (pictures, newest) = (pictures(), NewestFiles::default());
        let mut last = String::new();
        for n in 0..MOST_WORDS * 2 + 5 {
            last = pictures.keep(3, &format!("file{n}"), Some(1));
            assert!(lock(&pictures.kept).as_ref().unwrap().pictures.len() <= MOST_WORDS);
        }
        assert!(soon(&ask(&pictures, &newest, &last, 8)).is_some());
    }

    #[test]
    fn more_pictures_than_threads_are_all_made_and_the_threads_end() {
        let painter = Painter::new(|path, size| Some(format!("{path} {size}").into_bytes()));
        let hear: Vec<_> = (0..15)
            .map(|n| {
                let (tell, hear) = mpsc::channel();
                painter.order(Order { path: format!("{n}.png"), size: 64, answer: Box::new(move |bytes| drop(tell.send(bytes))) });
                hear
            })
            .collect();
        assert!(painter.threads() <= PAINTERS);
        assert!(hear.iter().all(|hear| soon(hear).is_some()));
        for _ in 0..200 {
            if painter.threads() == 0 {
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        panic!("a thread is still there");
    }

    #[test]
    fn what_is_still_waited_for_when_the_list_goes_is_answered_with_nothing() {
        let (tell, hear) = mpsc::channel();
        let order = |tell: mpsc::Sender<Option<Vec<u8>>>| Order { path: "x".into(), size: 1, answer: Box::new(move |bytes| drop(tell.send(bytes))) };
        let painter = Painter::new(|_, _| Some(vec![1]));
        // As if every thread had something to do that does not end.
        lock(&painter.orders).threads = PAINTERS;
        painter.order(order(tell.clone()));
        assert!(hear.try_recv().is_err());
        painter.close();
        assert_eq!(hear.try_recv(), Ok(None));
        painter.order(order(tell));
        assert_eq!(hear.try_recv(), Ok(None), "nor is anything taken after that");
    }
}
