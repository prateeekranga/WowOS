//! Checks against the real index of the machine they run on.
//!
//! Every test here is `#[ignore]`d, because the answer depends on the machine. Run them with
//!
//! ```text
//! cargo test -p wowos-shell files::live -- --ignored --nocapture --test-threads=1
//! ```
//!
//! They print counts, yes/no facts and times, and never a name, a folder or a path: the text a test
//! asks about is a neutral word, and no assertion message holds anything that came from the index.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use super::ole::Connection;
use super::reader::{Limits, Read, ReadEnd};
use super::*;

/// A connection of its own, on a thread of its own, with COM set up first and taken down last.
struct Live {
    connection: Connection,
    excluded: String,
    _com: ComGuard,
}

impl Live {
    fn new() -> Self {
        let com = ComGuard::multithreaded();
        let connection = Connection::open().expect("the index can be asked");
        Self { connection, excluded: exclusion_clause(&excluded_places()), _com: com }
    }

    /// A statement in the shape `build_sql` makes, with `first` as the column read as the name and
    /// `filter` after the places left out.
    fn statement(&self, top: usize, first: &str, filter: &str) -> String {
        format!(
            "SELECT TOP {top} {first}, System.ItemPathDisplay, System.FileAttributes, System.DateModified FROM SystemIndex WHERE SCOPE='file:'{}{filter}",
            self.excluded
        )
    }

    fn run(&self, sql: &str, want: usize, cap: usize) -> (Read, Duration) {
        let limits = Limits { deadline: Instant::now() + Duration::from_secs(30), want, cap };
        let started = Instant::now();
        let read = self.connection.query(sql, &limits, &|| false).expect("the statement runs");
        (read, started.elapsed())
    }
}

fn ms(duration: Duration) -> String {
    format!("{:.1} ms", duration.as_secs_f64() * 1000.0)
}

/// Runs `f` a few times (after one run that is not counted) and says the best and the middle time.
fn timed(repeats: usize, mut f: impl FnMut() -> (usize, usize, ReadEnd)) -> String {
    let _ = f();
    let mut times = Vec::new();
    let mut last = (0, 0, ReadEnd::Exhausted);
    for _ in 0..repeats {
        let started = Instant::now();
        last = f();
        times.push(started.elapsed());
    }
    times.sort();
    format!("best {} median {} (kept {}, seen {}, end {:?})", ms(times[0]), ms(times[times.len() / 2]), last.0, last.1, last.2)
}

fn describe(read: &Read) -> (usize, usize, ReadEnd) {
    (read.rows.len(), read.seen, read.end)
}

const WORDS: &[&str] = &["readme", "notes", "report", "index", "a", "ab"];

/// A prefix round as it is today (the display name only) against the same round with the OR over
/// the file name as well, and against the file name alone.
#[test]
#[ignore = "needs the real index"]
fn measure_the_prefix_round_with_and_without_the_or() {
    let live = Live::new();
    for word in WORDS {
        let display = format!(" AND System.ItemNameDisplay LIKE '{word}%'");
        let either = format!(" AND (System.FileName LIKE '{word}%' OR System.ItemNameDisplay LIKE '{word}%')");
        let file = format!(" AND System.FileName LIKE '{word}%'");
        // As the module reads today: 48 rows wanted, 3000 at most. And as it will: 200 and 20 000.
        for (want, cap) in [(48usize, 3000usize), (200, 20_000)] {
            for (label, filter) in [("display only", &display), ("file name OR display", &either), ("file name only", &file)] {
                let sql = live.statement(cap, "System.ItemNameDisplay", filter);
                let line = timed(5, || describe(&live.run(&sql, want, cap).0));
                println!("[prefix round] word#{} want {want} cap {cap}, {label}: {line}", WORDS.iter().position(|w| w == word).unwrap_or(0));
            }
        }
    }
}

/// Whether the last part of `System.ItemPathDisplay` is `System.FileName`, counted over a few
/// thousand rows, for files and for folders.
#[test]
#[ignore = "needs the real index"]
fn measure_the_file_name_against_the_end_of_the_path() {
    let live = Live::new();
    for word in ["a", "e", "re", "s"] {
        let sql = live.statement(6000, "System.FileName", &format!(" AND System.FileName LIKE '{word}%'"));
        let (read, took) = live.run(&sql, 6000, 6000);
        let (mut same, mut case_only, mut other) = ([0usize; 2], [0usize; 2], [0usize; 2]);
        for hit in &read.rows {
            let kind = usize::from(hit.is_folder());
            let leaf = last_component(&hit.path);
            if hit.name == leaf {
                same[kind] += 1;
            } else if hit.name.eq_ignore_ascii_case(leaf) || fold(&hit.name) == fold(leaf) {
                case_only[kind] += 1;
            } else {
                other[kind] += 1;
                // The shape of a difference, not its text: which one extends the other.
                println!(
                    "[file name = end of path] a difference: path end extends file name {}, file name extends path end {}, neither {}, lengths {} and {}",
                    leaf.starts_with(&hit.name),
                    hit.name.starts_with(leaf),
                    !leaf.starts_with(&hit.name) && !hit.name.starts_with(leaf),
                    hit.name.chars().count(),
                    leaf.chars().count()
                );
            }
        }
        println!(
            "[file name = end of path] prefix#{}: rows {} in {} | files: same {} case-only {} differ {} | folders: same {} case-only {} differ {}",
            word.len(),
            read.rows.len(),
            ms(took),
            same[0],
            case_only[0],
            other[0],
            same[1],
            case_only[1],
            other[1]
        );
    }
}

/// Whether the display name leaves out the extension where the file name has one, by extension.
#[test]
#[ignore = "needs the real index"]
fn measure_whether_the_display_name_drops_the_extension() {
    let live = Live::new();
    for ext in ["txt", "pdf", "docx", "png", "jpg", "json", "md", "rs", "lnk", "zip", "exe"] {
        let filter = format!(" AND System.FileName LIKE '%.{ext}'");
        let (files, _) = live.run(&live.statement(3000, "System.FileName", &filter), 3000, 3000);
        let (shown, _) = live.run(&live.statement(3000, "System.ItemNameDisplay", &filter), 3000, 3000);
        let shown: HashMap<String, String> = shown.rows.into_iter().map(|hit| (fold(&hit.path), hit.name)).collect();
        let (mut with, mut without, mut other, mut missing) = (0, 0, 0, 0);
        for hit in &files.rows {
            let Some(display) = shown.get(&fold(&hit.path)) else {
                missing += 1;
                continue;
            };
            if *display == hit.name {
                with += 1;
            } else if hit.name.get(..hit.name.len().saturating_sub(ext.len() + 1)) == Some(display.as_str()) {
                without += 1;
            } else {
                other += 1;
            }
        }
        println!("[display name, .{ext}] rows {}: shows the extension {with}, drops it {without}, differs otherwise {other}, not matched {missing}", files.rows.len());
    }
}

/// Whether `_` and `[` act as wildcards in the index's `LIKE`, which the escaping assumes.
#[test]
#[ignore = "needs the real index"]
fn measure_the_like_wildcards() {
    let live = Live::new();
    let count = |filter: &str| live.run(&live.statement(3000, "System.ItemNameDisplay", filter), 3000, 3000).0.rows.len();
    for word in ["readme", "notes", "report"] {
        let rest = &word[1..];
        let first = &word[..1];
        let plain = count(&format!(" AND System.FileName LIKE '{word}%'"));
        let underscore = count(&format!(" AND System.FileName LIKE '_{rest}%'"));
        let escaped_underscore = count(&format!(" AND System.FileName LIKE '[_]{rest}%'"));
        let set = count(&format!(" AND System.FileName LIKE '[{first}]{rest}%'"));
        let escaped_bracket = count(&format!(" AND System.FileName LIKE '[[]{first}]{rest}%'"));
        let percent_set = count(&format!(" AND System.FileName LIKE '[%]{rest}%'"));
        println!(
            "[like] plain {plain} | `_` as wildcard {underscore} (honoured: {}) | `[_]` {escaped_underscore} | `[x]` set {set} (honoured: {}) | `[[]x]` {escaped_bracket} | `[%]` {percent_set}",
            plain > 0 && underscore >= plain,
            plain > 0 && set == plain,
        );
    }
}

/// Whether a `SCOPE` value with an unusual character makes the statement fail.
#[test]
#[ignore = "needs the real index"]
fn measure_scope_values_with_unusual_characters() {
    let live = Live::new();
    let baseline = live.run(&live.statement(50, "System.ItemNameDisplay", " AND System.FileName LIKE 'a%'"), 50, 50).0.rows.len();
    println!("[scope] baseline rows {baseline}");
    for (label, place) in [
        ("hash", "C:/wowos-probe-zz#x"),
        ("percent", "C:/wowos-probe-zz%41x"),
        ("percent alone", "C:/wowos-probe-zz%"),
        ("bracket", "C:/wowos-probe-[zz]"),
        ("underscore", "C:/wowos-probe_zz"),
        ("non-ASCII", "C:/wowos-probe-\u{fc}\u{e9}\u{4e2d}"),
        ("quote doubled", "C:/wowos-probe-O''Brien"),
        ("replacement character", "C:/wowos-probe-\u{fffd}"),
        ("network path", "//wowos-probe-server/share/x"),
        ("ampersand and plus", "C:/wowos-probe-a&b+c"),
        ("space and parentheses", "C:/wowos-probe (x86)/y z"),
    ] {
        let sql = format!(
            "SELECT TOP 50 System.ItemNameDisplay, System.ItemPathDisplay, System.FileAttributes, System.DateModified FROM SystemIndex WHERE SCOPE='file:'{} AND NOT SCOPE='file:{place}' AND System.FileName LIKE 'a%'",
            live.excluded
        );
        let limits = Limits { deadline: Instant::now() + Duration::from_secs(10), want: 50, cap: 50 };
        match live.connection.query(&sql, &limits, &|| false) {
            Ok(read) => println!("[scope] {label}: statement ran, {} rows (same as without: {})", read.rows.len(), read.rows.len() == baseline),
            Err(error) => println!("[scope] {label}: statement FAILED, code {:#010x}", error.code().0 as u32),
        }
    }
}

/// Whether the look-alikes of the quote (typographic and full-width apostrophes) and of the three
/// characters that mean something after `LIKE` (full-width `%`, `_`, `[`) stay inside their quotes
/// and mean themselves: each is sent, as the end of a word, through `build_sql` in every round, and
/// the statement must run and must not match as many names as a wildcard would. The ASCII forms are
/// in as the controls (they are escaped by `like_literal`). Prints code points and counts only.
///
/// If one of them misbehaves, the way out is to map it to `_` in `like_literal` (a single-character
/// wildcard is harmless inside the quotes); this test then shows that it did.
#[test]
#[ignore = "needs the real index"]
fn measure_look_alike_characters_stay_inside_their_quotes() {
    let live = Live::new();
    let rows = |words: &[String], round: Round| -> Result<usize, u32> {
        let sql = build_sql(words, &live.excluded, round, 3000);
        let limits = Limits { deadline: Instant::now() + Duration::from_secs(10), want: usize::MAX, cap: 3000 };
        live.connection.query(&sql, &limits, &|| false).map(|read| read.seen).map_err(|error| error.code().0 as u32)
    };
    let plain = rows(&query_words("re"), Round::Prefix).unwrap_or(0);
    println!("[look-alikes] names that start with the plain two letters: {plain}");
    let (mut failed, mut wildcard_like) = (0, 0);
    for c in ['\'', '\u{2018}', '\u{2019}', '\u{201B}', '\u{2BC}', '\u{FF07}', '%', '_', '[', '\u{FF05}', '\u{FF3F}', '\u{FF3B}'] {
        let words = vec![format!("re{c}")];
        for round in [Round::Prefix, Round::Contains, Round::Exact] {
            match rows(&words, round) {
                Ok(seen) => {
                    // A wildcard would match about as many names as the plain letters do.
                    let like_a_wildcard = plain >= 10 && seen * 2 >= plain;
                    wildcard_like += usize::from(like_a_wildcard);
                    println!("[look-alikes] U+{:04X}, {round:?} round: the statement ran, {seen} names, matches like a wildcard: {like_a_wildcard}", u32::from(c));
                }
                Err(code) => {
                    failed += 1;
                    println!("[look-alikes] U+{:04X}, {round:?} round: the statement FAILED, code {code:#010x}", u32::from(c));
                }
            }
        }
    }
    println!("[look-alikes] statements that failed: {failed}, that matched like a wildcard: {wildcard_like}");
    assert_eq!((failed, wildcard_like), (0, 0));
}

/// How much of the head of a common word's rows is noise, and how many rows are read to keep 200.
#[test]
#[ignore = "needs the real index"]
fn measure_the_noise_at_the_head() {
    let live = Live::new();
    for word in WORDS {
        let sql = live.statement(3000, "System.ItemNameDisplay", &format!(" AND System.FileName LIKE '{word}%'"));
        let (all, _) = live.run(&sql, usize::MAX, 3000);
        let big = live.statement(20_000, "System.ItemNameDisplay", &format!(" AND System.FileName LIKE '{word}%'"));
        let (to_200, _) = live.run(&big, 200, 20_000);
        let (everything, took) = live.run(&big, usize::MAX, 20_000);
        println!(
            "[noise] word#{}: first 3000 rows: seen {} kept {} | to keep 200: seen {} kept {} end {:?} | all up to 20 000: seen {} kept {} end {:?} in {}",
            WORDS.iter().position(|w| w == word).unwrap_or(0),
            all.seen,
            all.rows.len(),
            to_200.seen,
            to_200.rows.len(),
            to_200.end,
            everything.seen,
            everything.rows.len(),
            everything.end,
            ms(took)
        );
    }
}

/// What it costs to read many rows: 48, 200, 1000 kept, and everything up to the cap.
#[test]
#[ignore = "needs the real index"]
fn measure_the_cost_of_reading_rows() {
    let live = Live::new();
    for word in ["a", "readme", "index", "re"] {
        let sql = live.statement(20_000, "System.ItemNameDisplay", &format!(" AND (System.FileName LIKE '{word}%' OR System.ItemNameDisplay LIKE '{word}%')"));
        for want in [48usize, 200, 1000, usize::MAX] {
            let line = timed(3, || describe(&live.run(&sql, want, 20_000).0));
            println!("[cost] word#{} want {}: {line}", WORDS.iter().position(|w| w == &word).unwrap_or(9), if want == usize::MAX { "all".to_string() } else { want.to_string() });
        }
    }
}

/// What reading rows costs without any name to narrow them: the statement hands over every
/// indexed item (up to the cap) and the reader keeps the ones nobody sets aside.
#[test]
#[ignore = "needs the real index"]
fn measure_reading_every_row() {
    let live = Live::new();
    let sql = live.statement(20_000, "System.ItemNameDisplay", "");
    for want in [48usize, 200, 1000, usize::MAX] {
        let line = timed(3, || describe(&live.run(&sql, want, 20_000).0));
        println!("[every row] want {}: {line}", if want == usize::MAX { "all".to_string() } else { want.to_string() });
    }
    // The statement alone, with one row asked for: the time of the query itself.
    let one = live.statement(1, "System.ItemNameDisplay", "");
    println!("[every row] TOP 1: {}", timed(5, || describe(&live.run(&one, 1, 1).0)));
}

/// What the reader and the noise rules themselves cost per row, with no index in it: rows from a
/// list, half of them noise. What is left of the time per row in the other measurements is Windows.
#[test]
#[ignore = "a timing, not a check"]
fn measure_our_own_cost_per_row() {
    use super::reader::{ListSource, read};
    let rows: Vec<Option<RawHit>> = (0..20_000)
        .map(|i| {
            let path = if i % 2 == 0 { format!(r"C:\Users\someone\Documents\Folder {i}\notes {i}.txt") } else { format!(r"C:\Users\someone\project\node_modules\pkg{i}\notes {i}.js") };
            Some(RawHit { name: format!("notes {i}"), path, attributes: 0x20, modified: Some(1_000_000) })
        })
        .collect();
    let limits = Limits { deadline: Instant::now() + Duration::from_secs(60), want: usize::MAX, cap: 20_000 };
    let started = Instant::now();
    let read = read(&mut ListSource::new(rows), &limits, &|| false).expect("read");
    let took = started.elapsed();
    println!("[own cost] {} rows read, {} kept in {} ({:.1} microseconds a row)", read.seen, read.rows.len(), ms(took), took.as_secs_f64() * 1e6 / read.seen as f64);
    let started = Instant::now();
    let hits = rank(read.rows, &["notes".to_string()], 8);
    println!("[own cost] ranking {} kept rows: {}", hits.len(), ms(started.elapsed()));
}

/// The exact round as one statement with OR, and as three separate statements.
#[test]
#[ignore = "needs the real index"]
fn measure_the_exact_round() {
    let live = Live::new();
    for word in WORDS {
        let one = format!(" AND (System.FileName LIKE '{word}' OR System.FileName LIKE '{word}.%' OR System.ItemNameDisplay LIKE '{word}')");
        let sql = live.statement(20_000, "System.ItemNameDisplay", &one);
        let line = timed(5, || describe(&live.run(&sql, EXACT_ROWS_WANTED, 20_000).0));
        println!("[exact] word#{} one statement with OR: {line}", WORDS.iter().position(|w| w == word).unwrap_or(0));
        let parts = [format!(" AND System.FileName LIKE '{word}'"), format!(" AND System.FileName LIKE '{word}.%'"), format!(" AND System.ItemNameDisplay LIKE '{word}'")];
        let started = Instant::now();
        let mut total = (0usize, 0usize);
        for _ in 0..5 {
            total = (0, 0);
            for part in &parts {
                let (read, _) = live.run(&live.statement(20_000, "System.ItemNameDisplay", part), EXACT_ROWS_WANTED, 20_000);
                total = (total.0 + read.rows.len(), total.1 + read.seen);
            }
        }
        println!("[exact] word#{} three statements: mean {} per set of three (kept {}, seen {})", WORDS.iter().position(|w| w == word).unwrap_or(0), ms(started.elapsed() / 5), total.0, total.1);
    }
}

/// The contains round (the words anywhere in the name) with and without the OR.
#[test]
#[ignore = "needs the real index"]
fn measure_the_contains_round() {
    let live = Live::new();
    for word in ["readme", "notes", "report", "ab"] {
        let display = format!(" AND System.ItemNameDisplay LIKE '%{word}%'");
        let either = format!(" AND (System.FileName LIKE '%{word}%' OR System.ItemNameDisplay LIKE '%{word}%')");
        for (label, filter) in [("display only", &display), ("file name OR display", &either)] {
            let sql = live.statement(20_000, "System.ItemNameDisplay", filter);
            let line = timed(3, || describe(&live.run(&sql, 200, 20_000).0));
            println!("[contains] word#{} {label}: {line}", WORDS.iter().position(|w| w == &word).unwrap_or(0));
        }
    }
}

// The whole of `search` -----------------------------------------------------------------------

fn search_summary(query: &str, limit: usize) -> String {
    let started = Instant::now();
    let result = search(query, limit);
    let took = started.elapsed();
    match result {
        Ok(hits) => {
            let ext_matches = hits.iter().filter(|hit| !hit.ext.is_empty()).count();
            let runs = hits.iter().filter(|hit| hit.runs).count();
            let folders = hits.iter().filter(|hit| hit.folder).count();
            format!("{} hits ({folders} folders, {ext_matches} with an extension, {runs} that run) in {}", hits.len(), ms(took))
        }
        Err(error) => format!("error after {}: {error:?}", ms(took)),
    }
}

#[test]
#[ignore = "needs the real index"]
fn search_times_for_ordinary_words() {
    // The first call connects; the later ones reuse the connection.
    for query in ["readme", "readme", "notes", "report", "a", "ab", "index", "readme notes", ".txt", "notes.txt", ".pdf", "x", "zzzqqqxx"] {
        println!("[search] {}: {}", query.chars().count(), search_summary(query, 8));
    }
}

#[test]
#[ignore = "needs the real index"]
fn a_typed_extension_finds_files_of_that_extension() {
    for ext in ["txt", "pdf", "md", "json", "png"] {
        let started = Instant::now();
        let Ok(hits) = search(&format!(".{ext}"), 20) else {
            println!("[extension] .{ext}: error");
            continue;
        };
        let right = hits.iter().filter(|hit| hit.ext == ext).count();
        println!("[extension] typed .{ext}: {} hits, {right} with that extension, in {}", hits.len(), ms(started.elapsed()));
    }
}

/// Takes real files from the index and types their whole name: each must come back first or near
/// it, however many longer names start with the same text.
#[test]
#[ignore = "needs the real index"]
fn the_exact_name_of_a_file_is_found() {
    let live = Live::new();
    for word in ["readme", "index", "notes", "report", "a"] {
        // Every 40th kept row of a long read: names from all over the list the index hands over.
        let sql = live.statement(20_000, "System.ItemNameDisplay", &format!(" AND (System.FileName LIKE '{word}%' OR System.ItemNameDisplay LIKE '{word}%')"));
        let (read, _) = live.run(&sql, 2000, 20_000);
        let samples: Vec<&RawHit> = read.rows.iter().step_by(40).take(25).collect();
        let (mut asked, mut found, mut first) = (0, 0, 0);
        for hit in samples {
            let name = hit.shown_name().to_string();
            let words = query_words(&name);
            if words.is_empty() || words.join(" ").chars().count() < 2 {
                continue;
            }
            // The text typed is the whole name, as a person would type it.
            let Ok(hits) = search(&words.join(" "), 8) else { continue };
            asked += 1;
            if hits.iter().any(|h| fold(&h.path) == fold(&hit.path)) {
                found += 1;
            }
            if hits.first().is_some_and(|h| fold(&h.path) == fold(&hit.path) || fold(&h.name) == fold(&name)) {
                first += 1;
            }
        }
        println!("[exact name] word#{}: asked {asked}, found among 8 {found}, first (or same name first) {first}", WORDS.iter().position(|w| w == &word).unwrap_or(0));
    }
}

#[test]
#[ignore = "needs the real index"]
fn two_searches_in_a_row_the_newer_replaces_the_older() {
    let older = std::thread::spawn(|| search("readme", 8));
    std::thread::sleep(Duration::from_millis(2));
    let newer = search("readme notes", 8);
    let older = older.join().expect("the older call returns");
    println!("[overlap] older: {}, newer: {}", older.map_or_else(|e| format!("{e:?}"), |h| format!("{} hits", h.len())), newer.map_or_else(|e| format!("{e:?}"), |h| format!("{} hits", h.len())));
}

/// `warm_up` returns at once; and what the first search after it (given time to connect) costs. Run
/// it alone: the worker is one per process, and any earlier search in the process would already
/// have connected. The first statement on a new connection is slower than later ones whatever the
/// connection cost, so this is a measurement and not a check of "as quick as the later ones".
#[test]
#[ignore = "needs the real index"]
fn measure_warm_up_and_the_first_search_after_it() {
    let started = Instant::now();
    warm_up();
    let returned = started.elapsed();
    std::thread::sleep(Duration::from_millis(500));
    let search_started = Instant::now();
    let result = search("readme", 8);
    println!("[warm up] warm_up returned in {}; the first search after 500 ms: {} in {}", ms(returned), if result.is_ok() { "answered" } else { "failed" }, ms(search_started.elapsed()));
    assert!(returned < Duration::from_millis(100));
}

/// However the index behaves, no call takes longer than the worst case (and a little for the scheduler).
#[test]
#[ignore = "needs the real index"]
fn no_call_takes_longer_than_the_worst_case_on_the_real_index() {
    let mut slowest = Duration::ZERO;
    let (mut answered, mut other) = (0, 0);
    for query in ["a", "e", "s", "re", "index", ".png", ".txt", "readme", "x", "report", "notes", "zzzqqqxx"] {
        for limit in [1, 8, MAX_LIMIT] {
            let started = Instant::now();
            let result = search(query, limit);
            slowest = slowest.max(started.elapsed());
            if result.is_ok() { answered += 1 } else { other += 1 }
        }
    }
    println!("[worst case] {answered} calls answered, {other} did not; the slowest took {} (worst case {})", ms(slowest), ms(WORST_CASE));
    assert!(slowest < WORST_CASE + Duration::from_millis(300));
}

/// The second opinion: Windows counts a program as dangerous and a text file as not. Reads the registry of
/// this machine, so it is run by hand.
#[test]
#[ignore]
fn windows_counts_exe_as_dangerous_and_txt_as_not() {
    assert_eq!(windows_says_dangerous("exe"), Some(true));
    assert_eq!(windows_says_dangerous("txt"), Some(false));
    assert_eq!(windows_says_dangerous("bat"), Some(true));
    // A kind Windows does not know is no, and a made-up one is not asked about.
    assert_eq!(windows_says_dangerous("qqqqzzzz"), Some(false));
    assert_eq!(windows_says_dangerous("a b"), None);
    println!("ok");
}
