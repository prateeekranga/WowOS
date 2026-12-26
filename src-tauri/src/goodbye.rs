//! The goodbye of a surface. A menu, a panel, Search, the App Grid and Quick Preview do not vanish when they are closed: their page fades them out in about
//! a tenth of a second, and only then is the window hidden. For the program they are closed from the first moment on: the record says so, the keyboard is
//! back where it was, and clicks go through to what lies beneath. Whoever asks for one again meanwhile has its window at once.
//!
//! One thing waits for the end. When Search or the App Grid goes because something is started from it (`Leave::Elsewhere`), nobody is handed the keyboard:
//! what comes up takes it. If nothing has by then, it goes to the window beneath when the fading one is hidden, and a letter typed before that is lost and
//! not written into a window that nobody meant.
//!
//! With fewer animations they vanish. So does an overlay that another one takes the place of. A panel that another panel replaces keeps its window. The
//! view of all windows has a way of its own to leave, and the previews at the dock go with the pointer.

use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use crate::previews::on_main;
use crate::store::{Shared, lock};

/// How long the window stays for it. The longest that a page takes is 140 ms (the App Grid), and the rest is for the message to get there. A page that is
/// late is cut short, and one that does not answer at all keeps nobody waiting.
const TIME: Duration = Duration::from_millis(180);

/// Whether surfaces say goodbye.
pub fn wanted(shared: &Shared) -> bool {
    !shared.state().appearance.reduce_motion
}

/// Runs `end` on the main thread when the time is over. If no thread can be had to wait on, it is run now: the surface goes without its goodbye then, but
/// it goes.
pub fn after(shared: &Shared, end: impl FnOnce(&Arc<Shared>) + Send + 'static) {
    let app = shared.app.clone();
    wait(
        TIME,
        end,
        move |end| {
            if let Some(shared) = crate::core(&app) {
                on_main(&shared, end);
            }
        },
        |end| on_main(shared, end),
        |work| thread::Builder::new().name("wowos-goodbye".into()).spawn(work).map(drop),
    );
}

/// `after`, with the thread made by `spawn`: `end` goes to `later` when `time` is over, or to `now` when there is no thread, and to one of the two only.
fn wait<E: Send + 'static>(
    time: Duration,
    end: E,
    later: impl FnOnce(E) + Send + 'static,
    now: impl FnOnce(E),
    spawn: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<()>,
) {
    // In a place that both can take it from: what is handed to a thread that is not made is lost with it.
    let end = Arc::new(Mutex::new(Some(end)));
    let kept = end.clone();
    let work = Box::new(move || {
        thread::sleep(time);
        let end = lock(&kept).take();
        if let Some(end) = end {
            later(end);
        }
    });
    if spawn(work).is_err() {
        let end = lock(&end).take();
        if let Some(end) = end {
            now(end);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc;

    use super::*;

    #[test]
    fn the_end_comes_when_the_time_is_over_and_once() {
        let (tell, hear) = mpsc::channel();
        let early = tell.clone();
        let start = std::time::Instant::now();
        let time = Duration::from_millis(30);
        wait(time, 7, move |n| tell.send((n, "later")).unwrap(), move |n| early.send((n, "now")).unwrap(), |work| {
            thread::Builder::new().spawn(work).map(drop)
        });
        assert_eq!(hear.recv_timeout(Duration::from_secs(5)), Ok((7, "later")));
        assert!(start.elapsed() >= time);
        assert!(hear.recv_timeout(Duration::from_millis(20)).is_err(), "and not a second time");
    }

    #[test]
    fn without_a_thread_the_end_comes_at_once() {
        let mut told = Vec::new();
        wait(
            Duration::from_secs(600),
            7,
            |_| panic!("nobody waited"),
            |n| told.push(n),
            |work| {
                drop(work);
                Err(std::io::Error::other("no thread"))
            },
        );
        assert_eq!(told, [7]);
    }
}
