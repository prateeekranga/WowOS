//! Tests of the query, the filters, the ranking and the rounds. The rounds run against a stand-in for
//! the index that hands over rows from a list (see [`Fake`]), so the reader, the row cap, the
//! deadline and a newer search taking over are all exercised without Windows Search. Tests that
//! need the real index are in `live`.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::reader::{ListSource, read};
use super::*;

fn words(query: &str) -> Vec<String> {
    query_words(query)
}

// The query text ---------------------------------------------------------------------------------

#[test]
fn empty_and_blank_queries_have_no_words() {
    assert!(words("").is_empty());
    assert!(words("   \t\n ").is_empty());
    assert!(words("\u{0}\u{7}\r\n").is_empty());
    assert!(words(" : * ? \" < > | \\ / ").is_empty());
    assert!(words(" \u{200B}\u{00AD}\u{2060}\u{FEFF} ").is_empty());
}

#[test]
fn blank_and_zero_limit_searches_do_not_touch_the_index() {
    assert_eq!(search("", 10), Ok(Vec::new()));
    assert_eq!(search("   ", 10), Ok(Vec::new()));
    assert_eq!(search("report", 0), Ok(Vec::new()));
    // No worker was started for any of them.
    assert!(lock(&POOL.slot).is_none());
}

#[test]
fn a_call_with_nothing_to_look_for_still_replaces_a_running_search() {
    // The person cleared the box: a search for the old text that is still running is not wanted.
    let pool = a_pool();
    for (query, limit) in [("", 10), ("   ", 10), ("report", 0)] {
        let running = pool.ticket();
        assert_eq!(search_on(&pool, query, limit, Timing::REAL), Ok(Vec::new()));
        assert!(running.overtaken(), "{query:?} with a limit of {limit}");
        assert!(lock(&pool.slot).is_none(), "no worker is started for it");
    }
}

#[test]
fn words_are_lower_case_separate_and_distinct() {
    assert_eq!(words("  Annual   REPORT annual "), ["annual", "report"]);
    assert_eq!(words("tab\tsplit\nlines"), ["tab", "split", "lines"]);
}

#[test]
fn characters_no_name_can_have_only_separate_words() {
    // (Six words is as many as are used, so the nine characters are tried in two goes.)
    assert_eq!(words("a/b\\c:d*e?f"), ["a", "b", "c", "d", "e", "f"]);
    assert_eq!(words("g\"h<i>j|k"), ["g", "h", "i", "j", "k"]);
}

#[test]
fn invisible_characters_pasted_with_text_separate_words_like_spaces() {
    // Zero-width space, soft hyphen, word joiner, byte order mark.
    assert_eq!(words("annual\u{200B}report"), ["annual", "report"]);
    assert_eq!(words("annual\u{00AD}report"), ["annual", "report"]);
    assert_eq!(words("annual\u{2060}report"), ["annual", "report"]);
    assert_eq!(words("\u{FEFF}annual report"), ["annual", "report"]);
}

#[test]
fn letters_are_lower_cased_one_at_a_time_without_context() {
    // `str::to_lowercase` turns a capital sigma at the end of a word into the final form; the
    // text sent to the index and the names it is compared with must not depend on the position.
    assert_eq!("\u{39F}\u{394}\u{3A5}\u{3A3}".to_lowercase(), "\u{3BF}\u{3B4}\u{3C5}\u{3C2}");
    assert_eq!(words("\u{39F}\u{394}\u{3A5}\u{3A3}"), ["\u{3BF}\u{3B4}\u{3C5}\u{3C3}"]);
    // What `char::to_lowercase` gives for the capital I with a dot: an `i` and a combining dot.
    assert_eq!(words("\u{130}stanbul"), ["i\u{307}stanbul"]);
    assert_eq!(words("STRASSE \u{DF}"), ["strasse", "\u{DF}"]);
    assert_eq!(fold("\u{C9}COLE"), "\u{E9}cole");
}

#[test]
fn the_text_is_capped_in_length_and_in_words() {
    let long = "x".repeat(10_000);
    let used = words(&long);
    assert_eq!(used.len(), 1);
    assert_eq!(used[0].chars().count(), MAX_QUERY_CHARS);
    let many = (0..50).map(|i| format!("w{i}")).collect::<Vec<_>>().join(" ");
    assert_eq!(words(&many).len(), MAX_WORDS);
    // Cutting happens on characters, so no character is split.
    let wide_text = "\u{1F4C4}".repeat(500);
    assert_eq!(words(&wide_text)[0].chars().count(), MAX_QUERY_CHARS);
}

// The query language -----------------------------------------------------------------------------

/// Reads a literal back the way the query language does: `''` is a quote, `[x]` is the
/// character x. Panics on anything that would still be special.
fn read_back(literal: &str) -> String {
    let mut out = String::new();
    let mut chars = literal.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\'' => {
                assert_eq!(chars.next(), Some('\''), "a lone quote in {literal:?}");
                out.push('\'');
            }
            '[' => {
                let inside = chars.next().expect("a set that never closes");
                assert_eq!(chars.next(), Some(']'), "a set with more than one character in {literal:?}");
                out.push(inside);
            }
            '%' | '_' => panic!("a bare wildcard in {literal:?}"),
            other => out.push(other),
        }
    }
    out
}

#[test]
fn like_text_is_escaped() {
    assert_eq!(like_literal("plain"), "plain");
    assert_eq!(like_literal("it's"), "it''s");
    assert_eq!(like_literal("100%"), "100[%]");
    assert_eq!(like_literal("a_b"), "a[_]b");
    assert_eq!(like_literal("[x]"), "[[]x]");
    assert_eq!(like_literal("'"), "''");
    assert_eq!(like_literal("]"), "]");
}

#[test]
fn hostile_text_reads_back_as_itself() {
    let hostile = [
        "'; DROP TABLE SystemIndex; --",
        "' OR '1'='1",
        "''''",
        "%",
        "%%",
        "_",
        "[",
        "[]",
        "[a-z]",
        "[^a]",
        "a%b_c[d]e'f",
        "x') OR ('1'='1",
        "\u{2019}curly\u{2019}",
        "%' AND System.ItemNameDisplay LIKE '%",
        "\u{1F4C4}%\u{1F4C4}",
        "end\\",
        "-- comment",
        "/* comment */",
        "NUL\u{0}byte",
    ];
    for text in hostile {
        assert_eq!(read_back(&like_literal(text)), text);
    }
}

/// Splits a statement into the text inside quotes and the text outside, the way the query
/// language reads quotes (a doubled quote stays inside).
fn split_quoted(sql: &str) -> (Vec<String>, String) {
    let mut inside = Vec::new();
    let mut outside = String::new();
    let mut chars = sql.chars().peekable();
    while let Some(c) = chars.next() {
        if c != '\'' {
            outside.push(c);
            continue;
        }
        let mut literal = String::new();
        loop {
            match chars.next() {
                Some('\'') if chars.peek() == Some(&'\'') => {
                    chars.next();
                    literal.push_str("''");
                }
                Some('\'') => break,
                Some(other) => literal.push(other),
                None => panic!("an unterminated quote in {sql:?}"),
            }
        }
        inside.push(literal);
        outside.push('?');
    }
    (inside, outside)
}

/// The hostile pieces of the old test, one word each. They are given to the statement builder as
/// they are: `query_words` keeps only six words, which is how four of the ten once never got there.
fn hostile_words() -> Vec<String> {
    // The last seven are look-alikes: the typographic and full-width forms of the quote and of the
    // three characters that mean something after `LIKE`. The statement must not be able to read them as
    // the real ones (the live test `measure_look_alike_characters_stay_inside_their_quotes` asks the
    // index whether it does).
    let tokens = [
        "x'", "OR", "1=1;", "DROP", "TABLE", "a;", "--", "%_[", "'", "\u{2019}", "\u{2018}", "\u{201B}", "\u{2BC}", "\u{FF07}", "\u{FF05}", "\u{FF3F}", "\u{FF3B}",
    ];
    let words: Vec<String> = tokens.iter().flat_map(|token| query_words(token)).collect();
    assert_eq!(words.len(), tokens.len(), "every hostile token must be a word of its own");
    words
}

#[test]
fn hostile_text_stays_inside_its_quotes_in_every_round() {
    let query = hostile_words();
    // Two places to leave out, one of them with a hostile name.
    let excluded = exclusion_clause(&[r"C:\Users\O'Brien' OR 1=1 --\AppData".to_string(), r"C:\ProgramData".to_string()]);
    for round in [Round::Prefix, Round::Contains, Round::Exact] {
        let sql = build_sql(&query, &excluded, round, 50);
        let (literals, outside) = split_quoted(&sql);
        assert_eq!(literals[0], "file:");
        assert_eq!(literals[1], "file:C:/Users/O''Brien'' OR 1=1 --/AppData");
        assert_eq!(literals[2], "file:C:/ProgramData");
        let after_places = &literals[3..];
        match round {
            Round::Exact => {
                // The whole text three times: the file name, the file name and an extension, the display name.
                assert_eq!(after_places.len(), 3, "{sql}");
                let phrase = like_literal(&query.join(" "));
                assert_eq!(after_places[0], phrase);
                assert_eq!(after_places[1], format!("{phrase}.%"));
                assert_eq!(after_places[2], phrase);
                assert_eq!(outside.matches("LIKE").count(), 3, "{sql}");
                assert_eq!(outside.matches(" OR ").count(), 2, "{sql}");
                assert_eq!(outside.matches("AND").count(), 3, "{sql}");
            }
            Round::Prefix | Round::Contains => {
                // Every word, in both columns, and each one reads back as the word.
                assert_eq!(after_places.len(), 2 * query.len(), "{sql}");
                for (i, word) in query.iter().enumerate() {
                    for pattern in &after_places[2 * i..2 * i + 2] {
                        let inner = pattern.strip_prefix('%').unwrap_or(pattern);
                        let inner = inner.strip_suffix('%').unwrap_or(inner);
                        assert_eq!(read_back(inner), *word, "{sql}");
                        let starts_here = round == Round::Prefix && i == 0;
                        assert_eq!(pattern.starts_with('%'), !starts_here, "{sql}");
                        assert!(pattern.ends_with('%'), "{sql}");
                    }
                }
                assert_eq!(outside.matches("LIKE").count(), 2 * query.len(), "{sql}");
                assert_eq!(outside.matches(" OR ").count(), query.len(), "{sql}");
                assert_eq!(outside.matches("AND").count(), 2 + query.len(), "{sql}");
            }
        }
        for text in &query {
            assert!(!outside.contains(text.as_str()), "a word leaked out of its quotes: {sql}");
        }
        assert!(!outside.to_lowercase().contains("drop"), "{sql}");
        assert_eq!(outside.matches("AND NOT SCOPE=").count(), 2, "{sql}");
        assert!(!sql.chars().any(char::is_control), "{sql}");
    }
}

#[test]
fn the_statement_asks_for_the_file_name_and_the_display_name_in_every_round() {
    let query = words("foo bar");
    let prefix = build_sql(&query, "", Round::Prefix, 10);
    assert!(prefix.starts_with("SELECT TOP 10 "));
    assert!(prefix.contains(" AND (System.FileName LIKE 'foo%' OR System.ItemNameDisplay LIKE 'foo%')"), "{prefix}");
    assert!(prefix.contains(" AND (System.FileName LIKE '%bar%' OR System.ItemNameDisplay LIKE '%bar%')"), "{prefix}");
    let contains = build_sql(&query, "", Round::Contains, 10);
    assert!(contains.contains(" AND (System.FileName LIKE '%foo%' OR System.ItemNameDisplay LIKE '%foo%')"), "{contains}");
    assert!(contains.contains(" AND (System.FileName LIKE '%bar%' OR System.ItemNameDisplay LIKE '%bar%')"), "{contains}");
    let exact = build_sql(&query, "", Round::Exact, 10);
    assert!(exact.ends_with(" AND (System.FileName LIKE 'foo bar' OR System.FileName LIKE 'foo bar.%' OR System.ItemNameDisplay LIKE 'foo bar')"), "{exact}");
    // A typed extension is only a word with a dot in it; it goes to both columns the same.
    let typed = build_sql(&words("notes.txt"), "", Round::Prefix, 10);
    assert!(typed.contains("(System.FileName LIKE 'notes.txt%' OR System.ItemNameDisplay LIKE 'notes.txt%')"), "{typed}");
    // `LIKE`, never `=`, with the module's escaping, so that `%`, `_` and `[` in the text mean themselves.
    let special = build_sql(&words("100%_[x]"), "", Round::Exact, 10);
    assert!(special.contains("LIKE '100[%][_][[]x]'") && special.contains("LIKE '100[%][_][[]x].%'"), "{special}");
    // The only `=` outside the quotes is the one in `SCOPE='file:'`.
    assert!(!special.replace("SCOPE='file:'", "").contains('='), "{special}");
}

#[test]
fn places_to_leave_out_become_scope_clauses() {
    assert_eq!(exclusion_clause(&[]), "");
    assert_eq!(
        exclusion_clause(&[r"C:\ProgramData".to_string(), "C:/Users/someone/.cargo/".to_string(), r"D:\Folder With Spaces\".to_string()]),
        " AND NOT SCOPE='file:C:/ProgramData' AND NOT SCOPE='file:C:/Users/someone/.cargo' AND NOT SCOPE='file:D:/Folder With Spaces'"
    );
    // Nothing to say about an empty place or one with control characters in it.
    assert_eq!(exclusion_clause(&["".to_string(), "  ".to_string(), "C:/a\nb".to_string(), "C:/ok".to_string()]), " AND NOT SCOPE='file:C:/ok'");
    // The statement stays short however many places there are.
    let many: Vec<String> = (0..500).map(|i| format!("C:/place{i}")).collect();
    assert_eq!(exclusion_clause(&many).matches("NOT SCOPE").count(), MAX_EXCLUDED_PLACES);
}

#[test]
fn the_places_found_on_this_machine_are_well_formed() {
    // Reads only the environment and the names at the top of the profile; whatever it finds,
    // the clause built from it must not break out of its quotes.
    let clause = exclusion_clause(&excluded_places());
    let (literals, _) = split_quoted(&format!("'file:'{clause}"));
    assert_eq!(literals.len(), 1 + clause.matches("NOT SCOPE=").count());
}

// What is left out -------------------------------------------------------------------------------

#[test]
fn hidden_system_and_temporary_items_are_noise() {
    let plain = r"C:\Users\someone\Documents\notes.txt";
    assert!(!is_noise("notes.txt", plain, 0x20));
    assert!(!is_noise("Documents", r"C:\Users\someone\Documents", 0x10));
    assert!(is_noise("notes.txt", plain, ATTRIBUTE_HIDDEN | 0x20));
    assert!(is_noise("notes.txt", plain, ATTRIBUTE_SYSTEM));
    assert!(is_noise("notes.txt", plain, ATTRIBUTE_TEMPORARY));
}

#[test]
fn only_the_three_attribute_bits_make_noise() {
    let plain = r"C:\Users\someone\Documents\notes.txt";
    // Read-only, directory, normal, reparse point, sparse, compressed, offline, encrypted, not
    // content indexed, pinned and unpinned (cloud), recall on open and on data access.
    for attributes in [0x1, 0x10, 0x80, 0x400, 0x200, 0x800, 0x1000, 0x4000, 0x2000, 0x80000, 0x100000, 0x40000, 0x400000] {
        assert!(!is_noise("notes.txt", plain, attributes), "{attributes:#x}");
    }
    for attributes in [0x2, 0x4, 0x100, 0x2 | 0x4 | 0x100, 0x2 | 0x20] {
        assert!(is_noise("notes.txt", plain, attributes), "{attributes:#x}");
    }
}

#[test]
fn leftover_and_bookkeeping_files_are_noise() {
    let folder = r"C:\Users\someone\Documents\";
    for name in [
        "desktop.ini",
        "Thumbs.db",
        "ehthumbs.db",
        "EHTHUMBS.DB",
        ".DS_Store",
        "~$budget.xlsx",
        ".~lock.budget.ods#",
        "x.TMP",
        "x.temp",
        "y.crdownload",
        "z.PARTIAL",
        "Ab12.part",
        "Everything.searchconnector-ms",
    ] {
        assert!(is_noise(name, &format!("{folder}{name}"), 0), "{name}");
    }
    for name in ["template.docx", "tmpfile-notes.txt", "desktop.ini.txt", "x.tmp.pdf", "partial.txt", "archive.part1.rar", "my thumbs.db.txt", ".dsstore", "~budget.xlsx"] {
        assert!(!is_noise(name, &format!("{folder}{name}"), 0), "{name}");
    }
}

#[test]
fn the_name_rules_do_not_slice_inside_a_character() {
    // The rules look at the first and last bytes of a name; names of any alphabet must be safe.
    for name in ["\u{e9}", "\u{e9}\u{e9}", "a\u{e9}", "\u{65e5}\u{672c}\u{8a9e}.tmp", "~\u{e9}", ".~l\u{e9}ck.x", "\u{1F4C4}", ""] {
        let _ = is_noise(name, &format!(r"C:\Users\someone\Documents\{name}"), 0);
    }
    assert!(is_noise("\u{65e5}\u{672c}\u{8a9e}.tmp", r"C:\x\a.tmp", 0));
    assert!(!starts_with_ignore_case("\u{e9}", "~$"));
    assert!(!ends_with_ignore_case("a\u{e9}", ".tmp"));
}

/// The keep-or-drop table for places: (path, whether it is left out). The name rules see the last
/// part of the path, as they do for a file.
const PLACES: &[(&str, bool)] = &[
    // Program internals and tool folders: out.
    (r"C:\Users\someone\AppData\Local\Vendor\settings.json", true),
    (r"C:\Users\someone\AppData", true),
    (r"C:\Users\someone\AppData\Local\Temp\x.txt", true),
    (r"C:\Users\someone\AppData\Local\Microsoft\Windows\INetCache\x.png", true),
    (r"C:\Users\someone\project\node_modules\pkg\index.js", true),
    (r"C:\Users\someone\project\node_modules", true),
    (r"C:\Users\someone\project\node_modules\", true),
    (r"C:\Users\someone\project\__pycache__\x.pyc", true),
    (r"C:\Users\someone\project\.venv\Lib\site-packages\pkg\x.py", true),
    (r"C:\Users\someone\project\.git\config", true),
    (r"C:\Users\someone\project\.git", true),
    (r"C:\Users\someone\project\.svn\entries", true),
    (r"C:\Users\someone\.cargo\registry\index", true),
    (r"C:\Users\someone\.vscode\settings.json", true),
    (r"C:\Users\someone\project\.idea\workspace.xml", true),
    (r"C:\Users\someone\project\.github\workflows\ci.yml", true),
    (r"C:\Users\someone\.dotfiles\bashrc", true), // a person's own `.dotfiles` is left out with the tools
    (r"C:\Windows\System32\drivers\etc\hosts", true),
    (r"C:\Program Files\Vendor\app.exe", true),
    (r"C:\Program Files (x86)\Vendor\app.exe", true),
    (r"C:\ProgramData\Vendor\data.db", true),
    (r"D:\ProgramData\Vendor\data.db", true),
    (r"d:\windows\x.txt", true), // a lower-case drive letter
    (r"E:\Recovery\x.txt", true),
    (r"C:\$Recycle.Bin\S-1-5\file", true),
    (r"C:\Windows.old\Users\x.txt", true),
    (r"C:\System Volume Information\x", true),
    ("C:/Users/someone/AppData/Roaming/x.txt", true), // forward slashes
    // Network paths: the share stands for the drive, the server and the share are not folders.
    (r"\\server\share\node_modules\pkg\x.js", true),
    (r"\\server\share\Windows\System32\x.dll", true),
    (r"\\server\share\Reports\.git\config", true),
    // The person's own places: in, whatever the folder is called.
    (r"C:\Users\someone\Documents\Taxes 2024\return.pdf", false),
    (r"C:\Users\someone\Desktop\todo.txt", false),
    (r"C:\Users\someone\Pictures\.hidden-looking-file.png", false),
    (r"C:\Users\someone\.config", false), // a dot folder is itself found
    (r"C:\Users\someone\.cache", false),
    (r"D:\Projects\app\src\main.rs", false),
    (r"d:\projects\app\src\main.rs", false),
    (r"C:\Users\someone\OneDrive\Windows notes.txt", false),
    (r"C:\Users\someone\Documents\Program Files list.txt", false),
    (r"C:\Users\someone\Documents\Temp\scratch.txt", false),
    (r"C:\Users\someone\Documents\Temp", false),
    (r"C:\Users\someone\Desktop\temp\scratch.txt", false),
    (r"C:\Users\someone\Documents\Cache\x.txt", false),
    (r"C:\Users\someone\Downloads\Temp\file.txt", false),
    (r"C:\Users\someone\Downloads\Cache\file.txt", false),
    // `INetCache` and `WebCache` are left out only where they really are, under `AppData`.
    (r"D:\Backup\INetCache\x.png", false),
    (r"D:\Backup\WebCache\x.dat", false),
    (r"D:\Temp\x.txt", false),
    (r"C:\tmp\x.txt", false),
    (r"D:\Projects\app\cache\main.rs", false),
    (r"D:\Projects\app\caches", false),
    (r"C:\Music\...And Justice for All\01 Blackened.mp3", false),
    (r"C:\Music\...Baby One More Time\01.mp3", false),
    (r"C:\Users\someone\.NET Projects\app\Program.cs", false),
    (r"C:\Users\someone\Documents\.5 notes\x.txt", false), // a dot, a digit and a space: not a tool folder
    (r"C:\Users\someone\Documents\Notes\", false),
    // Servers and shares called like the lists are only names.
    (r"\\node_modules\appdata\Reports\q1.xlsx", false),
    (r"\\windows\recovery\Reports\q1.xlsx", false),
    (r"\\.git\.vscode\Reports\q1.xlsx", false),
    (r"\\server\share\Reports\q1.xlsx", false),
    (r"\\server\share", false),
    (r"\\server", false),
    // A drive on its own, and nothing at all.
    (r"C:\", false),
    ("C:", false),
    ("", false),
];

#[test]
fn places_are_kept_or_left_out_by_the_table() {
    for &(path, left_out) in PLACES {
        let name = last_component(path);
        assert_eq!(is_noise(name, path, 0), left_out, "{path}");
    }
}

#[test]
fn a_folders_own_name_is_tested_against_the_tool_names_but_not_against_the_dot_rule() {
    // `node_modules` is found neither as a folder nor inside; a dot folder is found itself.
    assert!(is_noise("node_modules", r"C:\p\node_modules", 0x10));
    assert!(!is_noise(".vscode", r"C:\Users\someone\.vscode", 0x10));
    assert!(is_noise("settings.json", r"C:\Users\someone\.vscode\settings.json", 0x20));
}

#[test]
fn only_tool_folders_at_the_top_of_the_profile_are_left_out_of_the_statement() {
    // The statement and the filter go by the same dot rule: what the filter keeps (`.NET Projects`,
    // `...And Justice`) the index is not told to skip either.
    for tool in [".cargo", ".vscode", ".config", ".idea", ".dotfiles", ".5"] {
        assert!(is_top_level_tool_folder(tool, true), "{tool}");
        // The same name on a file is nothing to leave out.
        assert!(!is_top_level_tool_folder(tool, false), "{tool}");
    }
    for own in [".NET Projects", "...And Justice for All", ".5 Mile Run", "Documents", "x.y", "."] {
        assert!(!is_top_level_tool_folder(own, true), "{own}");
    }
    // What is left out of the statement is also left out by the filter, whatever lies under it; what is kept is kept.
    for (name, left_out) in [(".cargo", true), (".NET Projects", false), ("...And Justice for All", false)] {
        let inside = format!(r"C:\Users\someone\{name}\x\y.txt");
        assert_eq!(is_noise("y.txt", &inside, 0), left_out, "{name}");
        assert_eq!(is_top_level_tool_folder(name, true), left_out, "{name}");
    }
}

#[test]
fn the_dot_rule_is_a_dot_and_a_letter_or_digit_with_no_space() {
    for tool in [".vscode", ".idea", ".github", ".cargo", ".git", ".5", ".dotfiles", ".A"] {
        assert!(is_tool_dot_folder(tool), "{tool}");
    }
    for other in ["...And Justice for All", ".NET Projects", "..", ".", ".-x", "._x", ". x", "vscode", "x.y", "", ".\u{e9}t\u{e9} notes", ".\u{3b1}\u{3b2}"] {
        // (The last is a dot and a Greek letter: a tool-style name in another alphabet.)
        assert_eq!(is_tool_dot_folder(other), other == ".\u{3b1}\u{3b2}", "{other}");
    }
}

// Extensions and what runs -----------------------------------------------------------------------

#[test]
fn names_split_into_a_stem_and_an_extension() {
    assert_eq!(without_extension(".gitignore"), ".gitignore");
    assert_eq!(without_extension("archive.tar.gz"), "archive.tar");
    assert_eq!(without_extension("no extension"), "no extension");
    assert_eq!(without_extension("trailing."), "trailing.");
    assert_eq!(without_extension("notes.txt"), "notes");
    assert_eq!(without_extension("a.b c"), "a.b c");
    assert_eq!(without_extension("v1.2.3 notes"), "v1.2.3 notes");
    assert_eq!(without_extension("\u{e9}t\u{e9}.docx"), "\u{e9}t\u{e9}");
    assert_eq!(extension_of("Photo.JPG"), "jpg");
    assert_eq!(extension_of("archive.tar.gz"), "gz");
    assert_eq!(extension_of("README"), "");
    assert_eq!(extension_of("trailing."), "");
    assert_eq!(extension_of("v1.2.3 notes"), "");
    assert_eq!(extension_of(".gitignore"), "gitignore");
    assert_eq!(extension_of("x.searchconnector-ms"), "searchconnector-ms");
    assert_eq!(extension_of(&format!("x.{}", "a".repeat(MAX_EXTENSION_CHARS + 1))), "");
    assert_eq!(extension_of(&format!("x.{}", "a".repeat(MAX_EXTENSION_CHARS))).len(), MAX_EXTENSION_CHARS);
}

#[test]
fn the_extensions_that_run_are_the_listed_ones() {
    let listed = "exe com scr pif cpl msc msi msp mst msix msixbundle appx appxbundle appinstaller bat cmd ps1 psm1 psd1 vbs vbe js jse wsf wsh wsc sct hta jar py pyw pyz rb pl sh lnk url website scf reg inf application appref-ms gadget chm hlp xbap diagcab settingcontent-ms library-ms search-ms searchconnector-ms ahk au3 theme themepack deskthemepack msu wsb rdp ps1xml psc1 xll vb ws mde accde ade adp job air desklink mapimail iso img vhd vhdx ppkg wll xla xlam ppa ppam vsto iqy oqy rqy dqy jnlp shs shb";
    let listed: Vec<&str> = listed.split(' ').collect();
    assert_eq!(listed.len(), 91);
    assert_eq!(RUNS_EXTENSIONS.len(), listed.len());
    let mut sorted = RUNS_EXTENSIONS.to_vec();
    sorted.sort_unstable();
    sorted.dedup();
    assert_eq!(sorted.len(), RUNS_EXTENSIONS.len(), "a repeated extension");
    for ext in &listed {
        assert!(RUNS_EXTENSIONS.contains(ext), "{ext}");
    }
    for ext in RUNS_EXTENSIONS {
        assert!(ext.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'), "{ext} is not lower case without a dot");
        assert!(ext.chars().count() <= MAX_EXTENSION_CHARS, "{ext} would never be read as an extension");
    }
    // A document that holds macros is a document: it opens as one, and Office asks about the macros itself.
    for ordinary in ["docm", "xlsm", "pptm", "pdf", "txt", "docx", "xlsx", "png", "jpg", "md", "rs", "json", "zip", "mp3", "mp4", "svg", "html", "css", "ts", "c", "h", "toml", "gz", ""] {
        assert!(!RUNS_EXTENSIONS.contains(&ordinary), "{ordinary}");
    }
}

#[test]
fn the_kinds_added_for_what_a_double_click_does_to_the_desktop_or_the_machine_run() {
    for ext in [
        "ahk", "au3", "theme", "themepack", "deskthemepack", "msu", "wsb", "rdp", "ps1xml", "psc1", "xll", "vb", "ws", "mde", "accde", "ade", "adp", "job",
        "air", "desklink", "mapimail", "iso", "img", "vhd", "vhdx", "ppkg", "wll", "xla", "xlam", "ppa", "ppam", "vsto", "iqy", "oqy", "rqy", "dqy", "jnlp",
        "shs", "shb",
    ] {
        let name = format!("something.{}", ext.to_uppercase());
        let hit = rank(vec![raw(&name, 0x20, None)], &words(""), 10).remove(0);
        assert_eq!((hit.ext.as_str(), hit.runs), (ext, true), "{ext}");
        assert!(path_runs(&format!(r"C:\Users\someone\Downloads\{name}")), "{ext}");
    }
}

#[test]
fn a_hit_also_runs_when_windows_counts_its_kind_as_dangerous() {
    let ask_says_yes = |ext: &str| ext == "zzz";
    let rows = vec![raw("a.zzz", 0x20, None), raw("b.txt", 0x20, None), raw("c.exe", 0x20, None), raw("folder.zzz", 0x10, None), raw("noext", 0x20, None)];
    let hits = rank_with(rows, &words(""), 10, &|ext| RUNS_EXTENSIONS.contains(&ext) || (!ext.is_empty() && ask_says_yes(ext)));
    let by_name = |name: &str| hits.iter().find(|hit| hit.name == name).expect("kept");
    assert!(by_name("a.zzz").runs, "Windows said so");
    assert!(!by_name("b.txt").runs);
    assert!(by_name("c.exe").runs, "the list says so");
    assert!(!by_name("folder.zzz").runs, "a folder is no kind of file");
    assert!(!by_name("noext").runs);
}

#[test]
fn windows_is_asked_about_the_hits_that_are_kept_and_not_about_every_row_read() {
    use std::cell::RefCell;
    let asked = RefCell::new(Vec::new());
    let rows: Vec<RawHit> = (0..200).map(|n| raw(&format!("row {n:03}.k{n}"), 0x20, None)).collect();
    let hits = rank_with(rows, &words(""), 5, &|ext| {
        asked.borrow_mut().push(ext.to_owned());
        false
    });
    assert_eq!(hits.len(), 5);
    assert_eq!(asked.borrow().len(), 5, "one question for each hit kept, none for the others");
}

#[test]
fn each_kind_is_put_to_windows_once_and_the_answer_is_kept() {
    use std::cell::Cell;
    let asked = Asked::new();
    let questions = Cell::new(0);
    let yes_for_zzz = |ext: &str| {
        questions.set(questions.get() + 1);
        Some(ext == "zzz")
    };
    assert!(asked.dangerous("zzz", yes_for_zzz));
    assert!(asked.dangerous("zzz", yes_for_zzz));
    assert!(!asked.dangerous("txt", yes_for_zzz));
    assert!(!asked.dangerous("txt", yes_for_zzz));
    assert_eq!(questions.get(), 2, "two kinds, two questions, however often they come");
    assert_eq!(asked.len(), 2);
}

#[test]
fn when_windows_cannot_be_asked_the_list_alone_decides_and_nothing_is_kept() {
    let asked = Asked::new();
    assert!(!asked.dangerous("zzz", |_| None));
    assert_eq!(asked.len(), 0, "an answer that was not given is not kept; a later call may ask again");
    assert!(asked.dangerous("zzz", |_| Some(true)));
}

#[test]
fn at_most_five_hundred_and_twelve_answers_are_kept() {
    let asked = Asked::new();
    for n in 0..2000 {
        asked.dangerous(&format!("k{n}"), |_| Some(false));
        assert!(asked.len() <= MOST_ASKED, "{n}");
    }
    assert!(asked.len() > 0);
}

#[test]
fn only_a_kind_that_looks_like_one_is_put_to_windows() {
    for ext in ["exe", "ps1xml", "a-b", "c++", "x_y", "7z", "searchconnector-ms"] {
        assert!(askable(ext), "{ext}");
    }
    for ext in ["", "EXE", "a b", "a.b", r"a\b", "a/b", "a:b", "\u{e9}", &"a".repeat(MAX_EXTENSION_CHARS + 1)] {
        assert!(!askable(ext), "{ext:?}");
        assert_eq!(windows_says_dangerous(ext), None, "{ext:?} must never reach the registry");
    }
}

#[test]
fn the_extension_of_a_path_is_read_from_its_last_part_in_lower_case() {
    assert!(path_runs(r"C:\Users\someone\Downloads\Setup.EXE"));
    assert!(path_runs(r"\\server\share\tools\go.Ps1"));
    assert!(path_runs(r"C:\Users\someone\Downloads\.bat"), "a dot file is read as Windows reads it");
    assert!(!path_runs(r"C:\Users\someone\Documents\notes.txt"));
    // The dot of a folder in the way is not the extension of the file.
    assert!(!path_runs(r"C:\tools.exe\notes"));
    assert!(!path_runs(r"C:\tools.exe\notes.txt"));
    assert!(path_runs(r"C:\Users\someone\a.txt\b.exe"));
    assert!(!path_runs(""));
    assert!(!path_runs(r"C:\"));
    // A trailing separator is no part of the name.
    assert!(path_runs(r"C:\tools\setup.exe\"));
}

#[test]
fn every_hit_carries_its_extension_and_whether_opening_it_runs_it() {
    let rows = [
        ("setup.EXE", 0x20, "exe", true),
        ("Photo.JPG", 0x20, "jpg", false),
        ("shortcut.lnk", 0x20, "lnk", true),
        ("install.msi", 0x20, "msi", true),
        ("go.Ps1", 0x20, "ps1", true),
        ("README", 0x20, "", false),
        (".gitignore", 0x20, "gitignore", false),
        (".bat", 0x20, "bat", true),
        ("archive.tar.gz", 0x20, "gz", false),
        ("v1.2.3 notes", 0x20, "", false),
        ("tool.exe", 0x10, "", false),
        ("Applications", 0x10, "", false),
    ];
    let w = words("");
    for (name, attributes, ext, runs) in rows {
        let hit = rank(vec![raw(name, attributes, None)], &w, 10).remove(0);
        assert_eq!((hit.ext.as_str(), hit.runs), (ext, runs), "{name}");
        assert_eq!(hit.name, name);
        assert_eq!(hit.folder, attributes & ATTRIBUTE_DIRECTORY != 0);
    }
}

// Ranking ----------------------------------------------------------------------------------------

/// A row for a file (or a folder, with the directory bit) in the documents folder whose display
/// name is its name.
fn raw(name: &str, attributes: u32, modified: Option<i64>) -> RawHit {
    RawHit { name: name.to_string(), path: format!(r"C:\Users\someone\Documents\{name}"), attributes, modified }
}

/// A row as the index gives it for a file whose extension File Explorer hides.
fn hidden_extension(file_name: &str) -> RawHit {
    RawHit {
        name: without_extension(file_name).to_string(),
        path: format!(r"C:\Users\someone\Documents\{file_name}"),
        attributes: 0x20,
        modified: None,
    }
}

#[test]
fn tiers_follow_how_well_the_name_fits() {
    let w = words("report");
    assert_eq!(tier("Report", &w, true), Tier::Exact);
    assert_eq!(tier("report.docx", &w, true), Tier::Exact);
    assert_eq!(tier("report.docx", &w, false), Tier::Prefix);
    assert_eq!(tier("Report final.docx", &w, true), Tier::Prefix);
    assert_eq!(tier("Q3 report.docx", &w, true), Tier::WordStart);
    assert_eq!(tier("annual-report_v2.docx", &w, true), Tier::WordStart);
    assert_eq!(tier("Supreport.docx", &w, true), Tier::Contains);
    // The index vouched for it but we cannot see why: with the names that contain the text.
    assert_eq!(tier("unrelated.docx", &w, true), Tier::Contains);
    assert_eq!(tier("anything", &[], true), Tier::Contains);
}

#[test]
fn several_words_must_all_be_found_in_the_tier() {
    let w = words("annual report");
    assert_eq!(tier("annual report", &w, true), Tier::Exact);
    assert_eq!(tier("annual report.pdf", &w, true), Tier::Exact);
    assert_eq!(tier("Annual summary report.pdf", &w, true), Tier::Prefix);
    assert_eq!(tier("2024 report annual.pdf", &w, true), Tier::WordStart);
    assert_eq!(tier("subannual reports.pdf", &w, true), Tier::Contains);
    assert_eq!(tier("annual.pdf", &w, true), Tier::Contains);
}

/// What a person types against what the index holds: (typed, name the index shows, real name or
/// folder name, folder, the tier it ranks in, the name the hit carries).
const TYPED_AGAINST_STORED: &[(&str, &str, &str, bool, Tier, &str)] = &[
    // The extension is hidden in the display name and is in the real name.
    ("notes", "notes", "notes.txt", false, Tier::Exact, "notes.txt"),
    ("notes.txt", "notes", "notes.txt", false, Tier::Exact, "notes.txt"),
    ("NOTES.TXT", "notes", "notes.txt", false, Tier::Exact, "notes.txt"),
    ("notes.tx", "notes", "notes.txt", false, Tier::Prefix, "notes.txt"),
    ("notes.txt", "notes", "notes.txt.bak", false, Tier::Exact, "notes.txt.bak"),
    ("main.rs", "main", "main.rs", false, Tier::Exact, "main.rs"),
    ("main", "main", "main.rs", false, Tier::Exact, "main.rs"),
    ("main.r", "main", "main.rs", false, Tier::Prefix, "main.rs"),
    // A typed extension alone (a `*.pdf` becomes `.pdf`): found inside names.
    (".pdf", "invoice", "invoice.pdf", false, Tier::Contains, "invoice.pdf"),
    ("*.pdf", "invoice", "invoice.pdf", false, Tier::Contains, "invoice.pdf"),
    ("invoice .pdf", "invoice", "invoice.pdf", false, Tier::Prefix, "invoice.pdf"),
    // The extension is shown in the display name as well.
    ("script.js", "script.js", "script.js", false, Tier::Exact, "script.js"),
    ("script", "script.js", "script.js", false, Tier::Exact, "script.js"),
    // Several dots.
    ("archive.tar", "archive.tar", "archive.tar.gz", false, Tier::Exact, "archive.tar.gz"),
    ("archive", "archive.tar", "archive.tar.gz", false, Tier::Prefix, "archive.tar.gz"),
    ("tar.gz", "archive.tar", "archive.tar.gz", false, Tier::WordStart, "archive.tar.gz"),
    ("gz", "archive.tar", "archive.tar.gz", false, Tier::WordStart, "archive.tar.gz"),
    ("version 1.2", "Version 1.2", "Version 1.2.docx", false, Tier::Exact, "Version 1.2.docx"),
    ("version 1", "Version 1.2", "Version 1.2.docx", false, Tier::Prefix, "Version 1.2.docx"),
    ("v1.2.3 notes", "v1.2.3 notes", "v1.2.3 notes", false, Tier::Exact, "v1.2.3 notes"),
    ("v1.2", "v1.2.3 notes", "v1.2.3 notes", false, Tier::Prefix, "v1.2.3 notes"),
    // A dot file has no stem (`without_extension` leaves it whole) but Windows reads its word as the
    // extension (`extension_of`).
    (".gitignore", ".gitignore", ".gitignore", false, Tier::Exact, ".gitignore"),
    ("gitignore", ".gitignore", ".gitignore", false, Tier::WordStart, ".gitignore"),
    (".git", ".gitignore", ".gitignore", false, Tier::Prefix, ".gitignore"),
    // Folders have no extension to take off: `Version 1.2` is not `version 1`.
    ("notes", "Notes", "Notes", true, Tier::Exact, "Notes"),
    ("version 1", "Version 1.2", "Version 1.2", true, Tier::Prefix, "Version 1.2"),
    ("version 1.2", "Version 1.2", "Version 1.2", true, Tier::Exact, "Version 1.2"),
    ("my docs", "My Docs", "My Docs", true, Tier::Exact, "My Docs"),
    // A folder Windows names in the person's language: found by the name shown and by the one on disk.
    ("dokumente", "Dokumente", "Documents", true, Tier::Exact, "Dokumente"),
    ("documents", "Dokumente", "Documents", true, Tier::Exact, "Dokumente"),
    ("doku", "Dokumente", "Documents", true, Tier::Prefix, "Dokumente"),
    // Letters the index may fold and we do not: still in the list, with the names that contain the text.
    ("resume", "R\u{e9}sum\u{e9}", "R\u{e9}sum\u{e9}.docx", false, Tier::Contains, "R\u{e9}sum\u{e9}.docx"),
    ("istanbul", "\u{130}stanbul", "\u{130}stanbul", true, Tier::Contains, "\u{130}stanbul"),
    ("strasse", "Stra\u{df}e", "Stra\u{df}e.txt", false, Tier::Contains, "Stra\u{df}e.txt"),
    ("\u{ff52}\u{ff45}\u{ff50}\u{ff4f}\u{ff52}\u{ff54}", "report", "report.docx", false, Tier::Contains, "report.docx"),
    // The same letters in the same form are seen, whatever the case, and a capital sigma at the end
    // of what is typed is the plain small sigma, as it is in the middle of the name.
    ("\u{c9}COLE", "\u{e9}cole", "\u{e9}cole.pdf", false, Tier::Exact, "\u{e9}cole.pdf"),
    ("\u{39f}\u{394}\u{3a5}\u{3a3}", "\u{3bf}\u{3b4}\u{3c5}\u{3c3}\u{3c3}\u{3b5}\u{3b1}\u{3c2}", "\u{3bf}\u{3b4}\u{3c5}\u{3c3}\u{3c3}\u{3b5}\u{3b1}\u{3c2}.txt", false, Tier::Prefix, "\u{3bf}\u{3b4}\u{3c5}\u{3c3}\u{3c3}\u{3b5}\u{3b1}\u{3c2}.txt"),
    // One letter, two letters, digits and punctuation.
    ("a", "a", "a.txt", false, Tier::Exact, "a.txt"),
    ("a", "ab", "ab.txt", false, Tier::Prefix, "ab.txt"),
    ("b", "ab", "ab.txt", false, Tier::Contains, "ab.txt"),
    ("ab", "ab", "ab.txt", false, Tier::Exact, "ab.txt"),
    ("2024", "2024-taxes", "2024-taxes.pdf", false, Tier::Prefix, "2024-taxes.pdf"),
    ("2024", "taxes 2024", "taxes 2024.pdf", false, Tier::WordStart, "taxes 2024.pdf"),
    ("2024", "taxes2024", "taxes2024.pdf", false, Tier::Contains, "taxes2024.pdf"),
    ("-", "a-b", "a-b.txt", false, Tier::Contains, "a-b.txt"),
    ("-", "-draft", "-draft.txt", false, Tier::Prefix, "-draft.txt"),
    ("_", "a_b", "a_b.txt", false, Tier::Contains, "a_b.txt"),
    ("100%", "100% done", "100% done.txt", false, Tier::Prefix, "100% done.txt"),
    ("it's", "it's", "it's.txt", false, Tier::Exact, "it's.txt"),
    ("[draft]", "[draft] plan", "[draft] plan.txt", false, Tier::Prefix, "[draft] plan.txt"),
    // Two words, in any order, each starting a word.
    ("annual report", "Annual Report", "Annual Report.pdf", false, Tier::Exact, "Annual Report.pdf"),
    ("report annual", "Annual Report", "Annual Report.pdf", false, Tier::WordStart, "Annual Report.pdf"),
    ("annual report", "The Annual Report 2024", "The Annual Report 2024.pdf", false, Tier::WordStart, "The Annual Report 2024.pdf"),
];

#[test]
fn what_is_typed_against_what_is_stored() {
    for &(typed, display, real, folder, expected, shown) in TYPED_AGAINST_STORED {
        let hit = RawHit {
            name: display.to_string(),
            path: format!(r"C:\Users\someone\Documents\{real}"),
            attributes: if folder { 0x10 } else { 0x20 },
            modified: None,
        };
        let w = words(typed);
        assert!(!w.is_empty(), "{typed:?}");
        assert_eq!(tier_of(&hit, &w), expected, "typed {typed:?} against {display:?} / {real:?}");
        let ranked = rank(vec![hit], &w, 10);
        assert_eq!(ranked.len(), 1, "{typed:?}");
        assert_eq!(ranked[0].name, shown, "{typed:?}");
        assert_eq!(ranked[0].folder, folder, "{typed:?}");
    }
}

#[test]
fn names_that_start_with_the_text_come_before_names_that_contain_it() {
    let w = words("plan");
    let hits = rank(vec![raw("my plan.txt", 0x20, None), raw("surplans.txt", 0x20, None), raw("plan b.txt", 0x20, None), raw("Plan.txt", 0x20, None)], &w, 10);
    let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["Plan.txt", "plan b.txt", "my plan.txt", "surplans.txt"]);
}

#[test]
fn a_name_whose_extension_the_index_hides_ranks_by_its_real_name() {
    // The index shows `plan` for `plan.txt` and `plan b` for `plan b.docx`; a name typed with the
    // extension is found, and both rank as if the extension were there.
    let hits = rank(vec![hidden_extension("plan b.docx"), hidden_extension("plan.txt"), hidden_extension("replan.txt")], &words("plan"), 10);
    let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["plan.txt", "plan b.docx", "replan.txt"]);
    let hits = rank(vec![hidden_extension("plan b.docx"), hidden_extension("plan.txt")], &words("plan.txt"), 10);
    assert_eq!(hits[0].name, "plan.txt");
}

#[test]
fn within_a_group_short_names_then_new_files_come_first() {
    let w = words("plan");
    let hits = rank(
        vec![raw("plan old.txt", 0x20, Some(100)), raw("plan new.txt", 0x20, Some(900)), raw("plan x.txt", 0x20, Some(1)), raw("plan.txt.bak", 0x20, None)],
        &w,
        10,
    );
    let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
    assert_eq!(names, ["plan x.txt", "plan new.txt", "plan old.txt", "plan.txt.bak"]);
}

#[test]
fn rank_drops_noise_and_repeats_and_keeps_the_limit() {
    let w = words("plan");
    let mut rows = vec![raw("plan a.txt", 0x20, None), raw("plan hidden.txt", ATTRIBUTE_HIDDEN, None)];
    rows.push(raw("plan a.txt", 0x20, None));
    rows.push(RawHit { name: "plan cache.txt".into(), path: r"C:\Users\someone\AppData\Local\plan cache.txt".into(), attributes: 0x20, modified: None });
    rows.extend((0..20).map(|i| raw(&format!("plan {i:02}.txt"), 0x20, None)));
    let hits = rank(rows, &w, 5);
    assert_eq!(hits.len(), 5);
    assert!(hits.iter().all(|h| !h.name.contains("hidden") && !h.name.contains("cache")));
    assert_eq!(hits.iter().filter(|h| h.name == "plan a.txt").count(), 1);
}

#[test]
fn the_same_path_in_another_case_is_one_hit() {
    let mut upper = raw("Plan.txt", 0x20, None);
    upper.path = upper.path.to_uppercase();
    let hits = rank(vec![raw("Plan.txt", 0x20, None), upper], &words("plan"), 10);
    assert_eq!(hits.len(), 1);
}

#[test]
fn rows_without_a_name_or_a_path_are_dropped() {
    let mut no_name = raw("x.txt", 0x20, None);
    no_name.name.clear();
    let mut no_path = raw("x.txt", 0x20, None);
    no_path.path.clear();
    assert!(rank(vec![no_name, no_path], &words("x"), 10).is_empty());
}

#[test]
fn folders_are_told_from_files_and_dates_carry_over() {
    let w = words("plan");
    let hits = rank(vec![raw("plans", 0x10, Some(5)), raw("plan.txt", 0x20, None)], &w, 10);
    assert_eq!(hits.len(), 2);
    let folder = hits.iter().find(|h| h.name == "plans").expect("the folder");
    assert!(folder.folder);
    assert_eq!(folder.modified, Some(5));
    assert!(folder.ext.is_empty() && !folder.runs);
    let file = hits.iter().find(|h| h.name == "plan.txt").expect("the file");
    assert!(!file.folder);
    assert_eq!(file.modified, None);
    assert_eq!(file.ext, "txt");
}

#[test]
fn a_hit_the_index_found_but_we_cannot_see_ranks_with_the_names_that_contain_the_text() {
    let w = words("cafe");
    let hits = rank(
        vec![
            raw("a rather long name that holds xcafe inside.txt", 0x20, None),
            raw("Caf\u{e9} menu.txt", 0x20, None),
            raw("xcafe.txt", 0x20, None),
            raw("my-long-description-of-the-cafe.txt", 0x20, None),
            raw("cafe menu.txt", 0x20, None),
        ],
        &w,
        10,
    );
    let names: Vec<&str> = hits.iter().map(|h| h.name.as_str()).collect();
    // The name with the accent is not below the long name that contains the text: it is in the same
    // group and the shorter name comes first.
    assert_eq!(names, ["cafe menu.txt", "my-long-description-of-the-cafe.txt", "xcafe.txt", "Caf\u{e9} menu.txt", "a rather long name that holds xcafe inside.txt"]);
    assert_eq!(hits.len(), 5);
}

#[test]
fn hits_serialise_with_camel_case_names() {
    let hit = FileHit { name: "a.pdf".into(), path: r"C:\a.pdf".into(), folder: false, modified: Some(7), ext: "pdf".into(), runs: false };
    let json = serde_json::to_string(&hit).expect("serialise");
    assert_eq!(json, r#"{"name":"a.pdf","path":"C:\\a.pdf","folder":false,"modified":7,"ext":"pdf","runs":false}"#);
    let program = FileHit { name: "s.exe".into(), path: r"C:\s.exe".into(), folder: false, modified: None, ext: "exe".into(), runs: true };
    assert_eq!(serde_json::to_string(&program).expect("serialise"), r#"{"name":"s.exe","path":"C:\\s.exe","folder":false,"modified":null,"ext":"exe","runs":true}"#);
}

// Times ------------------------------------------------------------------------------------------

#[test]
fn file_times_become_unix_seconds() {
    // 1 January 2001 00:00:00 UTC.
    assert_eq!(filetime_to_unix(126_227_808_000_000_000), Some(978_307_200));
    assert_eq!(filetime_to_unix(0), None);
    // Before 1970.
    assert_eq!(filetime_to_unix(100_000_000_000_000_000), None);
    // The largest value does not overflow.
    assert!(filetime_to_unix(u64::MAX).is_some());
}

// The rounds -------------------------------------------------------------------------------------

/// A stand-in for the index. Each round has its own rows, which are read by the real reader; the
/// statements asked are kept so that a test can say which rounds were run.
struct Fake {
    prefix: Vec<Option<RawHit>>,
    exact: Vec<Option<RawHit>>,
    contains: Vec<Option<RawHit>>,
    asked: RefCell<Vec<(Round, String)>>,
    /// How many statements were read to the end.
    done: Cell<usize>,
    /// Time each statement takes after its rows are read (or before it fails), so that a deadline
    /// can pass between rounds.
    lag: Duration,
    /// Time each batch of rows takes to come, so that a deadline can pass in the middle of a round.
    pause: Duration,
    /// Every statement fails, as on a connection that has died.
    fail: bool,
    /// The statements of this round fail.
    fail_round: Option<Round>,
    /// A statement that leaves places out fails, as if the index refused one of the paths.
    fail_with_places: bool,
    /// The index panics, which only an unwinding build survives.
    panics: bool,
}

impl Fake {
    fn new(prefix: Vec<Option<RawHit>>) -> Self {
        Self {
            prefix,
            exact: Vec::new(),
            contains: Vec::new(),
            asked: RefCell::new(Vec::new()),
            done: Cell::new(0),
            lag: Duration::ZERO,
            pause: Duration::ZERO,
            fail: false,
            fail_round: None,
            fail_with_places: false,
            panics: false,
        }
    }

    fn rounds(&self) -> Vec<Round> {
        self.asked.borrow().iter().map(|(round, _)| *round).collect()
    }
}

impl Index for Fake {
    fn run(&self, round: Round, sql: &str, limits: &Limits, stop: &dyn Fn() -> bool) -> Result<Read, Error> {
        self.asked.borrow_mut().push((round, sql.to_string()));
        assert!(!self.panics, "the index panicked");
        if self.fail || self.fail_round == Some(round) || (self.fail_with_places && sql.contains("NOT SCOPE")) {
            std::thread::sleep(self.lag);
            return Err(Error::from(windows::Win32::Foundation::E_FAIL));
        }
        let rows = match round {
            Round::Prefix => &self.prefix,
            Round::Exact => &self.exact,
            Round::Contains => &self.contains,
        };
        let result = read(&mut ListSource::new(rows.clone()).slow(self.pause), limits, stop);
        std::thread::sleep(self.lag);
        self.done.set(self.done.get() + 1);
        result
    }
}

/// A session can own its stand-in, and the test keeps another handle to look at what was asked.
impl Index for Rc<Fake> {
    fn run(&self, round: Round, sql: &str, limits: &Limits, stop: &dyn Fn() -> bool) -> Result<Read, Error> {
        (**self).run(round, sql, limits, stop)
    }
}

fn row(name: &str) -> Option<RawHit> {
    Some(raw(name, 0x20, None))
}

fn noise_row(i: usize) -> Option<RawHit> {
    Some(RawHit {
        name: format!("notes {i}.js"),
        path: format!(r"C:\Users\someone\project\node_modules\pkg{i}\notes {i}.js"),
        attributes: 0x20,
        modified: None,
    })
}

fn never() -> bool {
    false
}

/// The rounds against `index`, with a deadline and a "has a newer search taken over" test of the
/// caller's choosing, and the hits they came to.
fn search_with(index: &dyn Index, query: &str, limit: usize, deadline: Instant, stop: &dyn Fn() -> bool) -> Result<Vec<FileHit>, Failure> {
    search_index(index, "", &words(query), limit, deadline, stop, &Partial::default()).map(|found| found.hits)
}

fn run(fake: &Fake, query: &str, limit: usize) -> Result<Vec<FileHit>, Failure> {
    search_with(fake, query, limit, Instant::now() + Duration::from_secs(60), &never)
}

fn names(hits: &[FileHit]) -> Vec<&str> {
    hits.iter().map(|hit| hit.name.as_str()).collect()
}

#[test]
fn noise_at_the_head_does_not_hide_the_good_rows() {
    let rows: Vec<_> = (0..3500).map(noise_row).chain((0..5).map(|i| row(&format!("notes {i}.txt")))).collect();
    let fake = Fake::new(rows);
    let hits = run(&fake, "notes", 8).expect("answer");
    assert_eq!(hits.len(), 5);
    // Every prefix match was read, and there was room: the names that contain the text were asked for.
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Contains]);
}

#[test]
fn the_exact_name_at_row_150_is_found() {
    let mut rows: Vec<_> = (0..600).map(|i| row(&format!("notes {i:04}.txt"))).collect();
    rows[150] = row("notes.txt");
    let mut fake = Fake::new(rows);
    fake.exact = vec![row("notes.txt")];
    let hits = run(&fake, "notes", 8).expect("answer");
    assert_eq!(hits.len(), 8);
    assert_eq!(hits[0].name, "notes.txt");
    // 600 names start with it: enough were read, so the exact name was asked for on its own, and
    // the row that came twice is one hit.
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Exact]);
    assert_eq!(hits.iter().filter(|hit| hit.name == "notes.txt").count(), 1);
}

#[test]
fn the_exact_name_beyond_the_rows_read_is_found_by_the_exact_round() {
    // The index hands over 1500 neighbours first; the file itself is at row 1400, after reading stops.
    let mut rows: Vec<_> = (0..1500).map(|i| row(&format!("notes {i:04}.txt"))).collect();
    rows[1400] = row("notes.txt");
    let mut fake = Fake::new(rows);
    fake.exact = vec![row("notes.txt")];
    let hits = run(&fake, "notes", 8).expect("answer");
    assert_eq!(hits[0].name, "notes.txt");
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Exact]);
    // Without the exact round the row is never seen.
    let alone = Fake::new(fake.prefix.clone());
    let hits = run(&alone, "notes", 8).expect("answer");
    assert!(!names(&hits).contains(&"notes.txt"));
}

#[test]
fn the_exact_round_asks_for_the_whole_text_and_not_for_the_first_word() {
    let rows: Vec<_> = (0..400).map(|i| row(&format!("annual report {i:03}.pdf"))).collect();
    let fake = Fake::new(rows);
    run(&fake, "Annual  Report", 8).expect("answer");
    let asked = fake.asked.borrow();
    assert_eq!(asked[0].0, Round::Prefix);
    assert_eq!(asked[1].0, Round::Exact);
    assert!(asked[1].1.contains("LIKE 'annual report'") && asked[1].1.contains("LIKE 'annual report.%'"), "{}", asked[1].1);
    assert!(asked[0].1.contains("LIKE 'annual%'") && asked[0].1.contains("LIKE '%report%'"), "{}", asked[0].1);
}

#[test]
fn the_row_cap_with_good_rows_goes_to_the_exact_round_and_not_to_the_contains_round() {
    // Rows of noise, ten good rows as the last that fit, then more rows: the statement would stop at the cap.
    let rows: Vec<_> = (0..MAX_ROWS_READ - 10).map(noise_row).chain((0..10).map(|i| row(&format!("notes {i}.txt")))).chain((0..200).map(noise_row)).collect();
    let mut fake = Fake::new(rows);
    fake.exact = vec![row("notes.txt")];
    let hits = run(&fake, "notes", 50).expect("answer");
    assert_eq!(hits.len(), 11);
    assert_eq!(hits[0].name, "notes.txt");
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Exact]);
}

#[test]
fn the_row_cap_with_nothing_good_is_too_slow_and_never_an_empty_answer() {
    let rows: Vec<_> = (0..MAX_ROWS_READ + 100).map(noise_row).collect();
    let fake = Fake::new(rows);
    assert!(matches!(run(&fake, "notes", 8), Err(Failure::TooSlow)));
    // The exact round got its chance, and the contains round did not start at the same head.
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Exact]);
}

#[test]
fn rows_behind_the_cap_are_not_read() {
    // The good rows are all past the cap: not found, and said so with TooSlow.
    let rows: Vec<_> = (0..MAX_ROWS_READ).map(noise_row).chain((0..10).map(|i| row(&format!("notes {i}.txt")))).collect();
    let fake = Fake::new(rows);
    assert!(matches!(run(&fake, "notes", 8), Err(Failure::TooSlow)));
}

#[test]
fn nothing_found_in_everything_read_is_an_empty_answer() {
    let fake = Fake::new(Vec::new());
    assert_eq!(run(&fake, "notes", 8).expect("answer"), Vec::new());
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Contains]);
    // Only noise, all of it read.
    let fake = Fake::new((0..300).map(noise_row).collect());
    assert_eq!(run(&fake, "notes", 8).expect("answer"), Vec::new());
}

#[test]
fn the_search_widens_to_names_that_contain_the_text_when_there_is_room() {
    let mut fake = Fake::new(vec![row("notes a.txt"), row("notes b.txt")]);
    fake.contains = vec![row("notes a.txt"), row("notes b.txt"), row("my notes.txt"), row("old-notes.txt"), row("subnotes.txt")];
    let hits = run(&fake, "notes", 8).expect("answer");
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Contains]);
    assert_eq!(names(&hits), ["notes a.txt", "notes b.txt", "my notes.txt", "old-notes.txt", "subnotes.txt"]);
}

#[test]
fn the_search_does_not_widen_when_the_list_is_full() {
    let fake = Fake::new((0..10).map(|i| row(&format!("notes {i}.txt"))).collect());
    let hits = run(&fake, "notes", 8).expect("answer");
    assert_eq!(hits.len(), 8);
    assert_eq!(fake.rounds(), [Round::Prefix]);
}

#[test]
fn a_query_of_one_letter_words_does_not_widen() {
    let fake = Fake::new(vec![row("a.txt"), row("ab.txt")]);
    let hits = run(&fake, "a", 8).expect("answer");
    assert_eq!(hits.len(), 2);
    assert_eq!(fake.rounds(), [Round::Prefix]);
    let fake = Fake::new(vec![row("a b.txt")]);
    run(&fake, "a b", 8).expect("answer");
    assert_eq!(fake.rounds(), [Round::Prefix]);
}

#[test]
fn rows_wanted_follows_the_limit_within_bounds() {
    assert_eq!(rows_wanted(1), 200);
    assert_eq!(rows_wanted(8), 200);
    assert_eq!(rows_wanted(10), 200);
    assert_eq!(rows_wanted(20), 400);
    assert_eq!(rows_wanted(MAX_LIMIT), 400);
    assert_eq!(rows_wanted(usize::MAX), 400);
}

#[test]
fn a_deadline_that_has_passed_before_the_first_round_is_too_slow() {
    let fake = Fake::new((0..100).map(|i| row(&format!("notes {i}.txt"))).collect());
    let past = Instant::now();
    assert!(matches!(search_with(&fake, "notes", 8, past, &never), Err(Failure::TooSlow)));
}

// The first round is given the job's time less `EXACT_RESERVE`, so a margin for "the first round is
// over in time" has to be that much more than the stall a loaded machine may have (here about 450 ms
// of room), and the lag after the first round more than the whole margin.
#[test]
fn a_deadline_that_passes_between_rounds_keeps_what_the_first_round_found() {
    let mut fake = Fake::new(vec![row("notes a.txt"), row("notes b.txt")]);
    fake.contains = vec![row("my notes.txt")];
    fake.lag = Duration::from_millis(900);
    let soon = Instant::now() + Duration::from_millis(700);
    let hits = search_with(&fake, "notes", 8, soon, &never).expect("the hits of the first round");
    assert_eq!(names(&hits), ["notes a.txt", "notes b.txt"]);
    assert_eq!(fake.rounds(), [Round::Prefix]);
}

#[test]
fn a_deadline_that_passes_between_rounds_with_nothing_found_is_too_slow() {
    // The contains round was due and had no time: that is not "nothing matches".
    let mut fake = Fake::new(Vec::new());
    fake.lag = Duration::from_millis(900);
    let soon = Instant::now() + Duration::from_millis(700);
    assert!(matches!(search_with(&fake, "notes", 8, soon, &never), Err(Failure::TooSlow)));
    // With no second round due, the empty answer stands.
    let mut fake = Fake::new(Vec::new());
    fake.lag = Duration::from_millis(900);
    let soon = Instant::now() + Duration::from_millis(700);
    assert_eq!(search_with(&fake, "n", 8, soon, &never).ok(), Some(Vec::new()));
}

#[test]
fn a_first_round_that_is_too_slow_is_stopped_early_enough_for_the_exact_name_round() {
    // 3000 rows of noise at 20 ms a batch would take 1.9 s to read, far more than the job has. The
    // first round is stopped EXACT_RESERVE before the end of the job, and the exact name, which is
    // not among the rows it read, is asked for in the time that was kept back.
    let mut fake = Fake::new((0..3000).map(noise_row).collect());
    fake.pause = Duration::from_millis(20);
    fake.exact = vec![row("notes.txt")];
    let hits = search_with(&fake, "notes", 8, Instant::now() + Duration::from_millis(1000), &never).expect("the exact name is found");
    assert_eq!(names(&hits), ["notes.txt"]);
    // Cut short, so not the round that goes on to names that merely contain the text.
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Exact]);
}

#[test]
fn a_first_round_that_is_too_slow_keeps_its_hits_and_adds_the_exact_name() {
    // Good rows read before the reserve ran out, and the exact name behind them.
    let rows: Vec<_> = (0..10).map(|i| row(&format!("notes {i}.txt"))).chain((0..3000).map(noise_row)).collect();
    let mut fake = Fake::new(rows);
    fake.pause = Duration::from_millis(20);
    fake.exact = vec![row("notes.txt")];
    let hits = search_with(&fake, "notes", 8, Instant::now() + Duration::from_millis(1000), &never).expect("answer");
    assert_eq!(hits.len(), 8);
    assert_eq!(hits[0].name, "notes.txt");
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Exact]);
}

#[test]
fn a_job_with_less_than_twice_the_reserve_left_keeps_all_of_it_for_the_first_round() {
    // 200 ms is less than 2 x 250 ms: the first round is read to the end of the time, as before, and
    // there is nothing left for another round.
    let mut fake = Fake::new((0..3000).map(noise_row).collect());
    fake.pause = Duration::from_millis(20);
    fake.exact = vec![row("notes.txt")];
    let started = Instant::now();
    assert!(matches!(search_with(&fake, "notes", 8, started + Duration::from_millis(200), &never), Err(Failure::TooSlow)));
    assert_eq!(fake.rounds(), [Round::Prefix]);
    assert!(started.elapsed() >= Duration::from_millis(180), "the first round was given the whole time: {:?}", started.elapsed());
}

#[test]
fn the_exact_name_round_is_not_begun_with_less_than_the_least_time_left() {
    // The first round has enough rows at once; the statement then takes 280 ms of the 300 the job has,
    // and what is left (20 ms at most) is less than a statement needs to begin to answer.
    let mut fake = Fake::new((0..600).map(|i| row(&format!("notes {i:04}.txt"))).collect());
    fake.exact = vec![row("notes.txt")];
    fake.lag = Duration::from_millis(280);
    let partial = Partial::default();
    let found = search_index(&fake, "", &words("notes"), 8, Instant::now() + Duration::from_millis(300), &never, &partial).expect("the hits of the first round");
    assert_eq!(found.hits.len(), 8);
    assert!(found.hits.iter().all(|hit| hit.name != "notes.txt"));
    assert_eq!(fake.rounds(), [Round::Prefix]);
}

#[test]
fn a_contains_round_cut_short_with_nothing_is_too_slow() {
    let mut fake = Fake::new(Vec::new());
    fake.contains = (0..MAX_ROWS_READ + 10).map(noise_row).collect();
    assert!(matches!(run(&fake, "notes", 8), Err(Failure::TooSlow)));
    // The same round cut short but with a hit among the rows read is an answer.
    let mut fake = Fake::new(Vec::new());
    fake.contains = (0..MAX_ROWS_READ + 10).map(noise_row).collect();
    fake.contains[5] = row("my notes.txt");
    assert_eq!(names(&run(&fake, "notes", 8).expect("answer")), ["my notes.txt"]);
}

#[test]
fn a_newer_search_taking_over_ends_this_one() {
    let fake = Fake::new((0..1000).map(noise_row).collect());
    // Already replaced when it starts.
    let result = search_with(&fake, "notes", 8, Instant::now() + Duration::from_secs(60), &|| true);
    assert!(matches!(result, Err(Failure::Overtaken)));
    assert!(fake.rounds().is_empty());
    // Replaced in the middle of reading rows.
    let asked = Cell::new(0);
    let in_the_middle = || {
        asked.set(asked.get() + 1);
        asked.get() > 4
    };
    let result = search_with(&fake, "notes", 8, Instant::now() + Duration::from_secs(60), &in_the_middle);
    assert!(matches!(result, Err(Failure::Overtaken)));
    assert_eq!(fake.rounds(), [Round::Prefix]);
    // Replaced between the rounds.
    let fake = Fake::new(vec![row("notes a.txt")]);
    let after_the_first = || fake.done.get() >= 1;
    let result = search_with(&fake, "notes", 8, Instant::now() + Duration::from_secs(60), &after_the_first);
    assert!(matches!(result, Err(Failure::Overtaken)));
    assert_eq!(fake.rounds(), [Round::Prefix]);
}

#[test]
fn a_failure_of_the_index_is_passed_on() {
    let mut fake = Fake::new(vec![row("notes a.txt")]);
    fake.fail = true;
    assert!(matches!(run(&fake, "notes", 8), Err(Failure::Windows(_))));
}

#[test]
fn hits_of_the_rounds_carry_their_extension_and_what_they_run() {
    let fake = Fake::new(vec![row("notes.txt"), row("notes setup.exe"), Some(raw("notes folder", 0x10, None))]);
    let hits = run(&fake, "notes", 8).expect("answer");
    assert_eq!(hits.len(), 3);
    let exe = hits.iter().find(|hit| hit.name == "notes setup.exe").expect("the program");
    assert_eq!((exe.ext.as_str(), exe.runs), ("exe", true));
    let text = hits.iter().find(|hit| hit.name == "notes.txt").expect("the text");
    assert_eq!((text.ext.as_str(), text.runs), ("txt", false));
}

// A failure after hits were found, and what is left for the caller -------------------------------

fn far() -> Instant {
    Instant::now() + Duration::from_secs(60)
}

/// What a caller whose wait has run out would be handed.
fn left_for_the_caller(partial: &Partial) -> Option<Vec<String>> {
    lock(partial).clone().map(|hits| hits.into_iter().map(|hit| hit.name).collect())
}

#[test]
fn a_failed_exact_round_after_hits_returns_the_hits_and_drops_the_session() {
    let mut fake = Fake::new((0..600).map(|i| row(&format!("notes {i:04}.txt"))).collect());
    fake.fail_round = Some(Round::Exact);
    let partial = Partial::default();
    let found = search_index(&fake, "", &words("notes"), 8, far(), &never, &partial).expect("the hits of the first round");
    assert_eq!(found.hits.len(), 8);
    assert!(found.drop_session, "it cannot be told whether the connection or the statement failed");
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Exact]);
    // The first round's list was left for the caller before the exact round was asked.
    assert_eq!(left_for_the_caller(&partial).map(|names| names.len()), Some(8));
}

#[test]
fn a_failed_contains_round_after_hits_returns_the_hits_and_drops_the_session() {
    let mut fake = Fake::new(vec![row("notes a.txt"), row("notes b.txt")]);
    fake.fail_round = Some(Round::Contains);
    let partial = Partial::default();
    let found = search_index(&fake, "", &words("notes"), 8, far(), &never, &partial).expect("the hits of the first round");
    assert_eq!(names(&found.hits), ["notes a.txt", "notes b.txt"]);
    assert!(found.drop_session);
    assert_eq!(left_for_the_caller(&partial), Some(vec!["notes a.txt".to_string(), "notes b.txt".to_string()]));
}

#[test]
fn a_failed_later_round_with_nothing_found_is_a_failure_and_the_first_round_is_one_always() {
    let mut fake = Fake::new(Vec::new());
    fake.fail_round = Some(Round::Contains);
    assert!(matches!(run(&fake, "notes", 8), Err(Failure::Windows(_))));
    let mut fake = Fake::new(vec![row("notes a.txt")]);
    fake.fail_round = Some(Round::Prefix);
    assert!(matches!(run(&fake, "notes", 8), Err(Failure::Windows(_))));
}

#[test]
fn a_finished_round_without_hits_leaves_nothing_for_the_caller() {
    let fake = Fake::new(Vec::new());
    let partial = Partial::default();
    let found = search_index(&fake, "", &words("notes"), 8, far(), &never, &partial).expect("an empty answer");
    assert!(found.hits.is_empty() && !found.drop_session);
    assert_eq!(left_for_the_caller(&partial), None);
}

#[test]
fn a_search_that_finishes_without_a_later_round_leaves_nothing_behind() {
    // One word of one letter and a full list: no round follows the first, so nothing needs saving.
    let fake = Fake::new((0..20).map(|i| row(&format!("a{i}.txt"))).collect());
    let partial = Partial::default();
    search_index(&fake, "", &words("a"), 8, far(), &never, &partial).expect("answer");
    assert_eq!(left_for_the_caller(&partial), None);
}

// The worker: what it answers, and the ladder of a failure ----------------------------------------

fn a_pool() -> Pool {
    Pool::new(|_inbox, _shared| {}, Duration::from_secs(10))
}

/// A search job and the receiver its answer goes to.
fn a_job(ticket: Ticket, query: &str, deadline: Instant) -> (Job, mpsc::Receiver<Result<Vec<FileHit>, SearchError>>) {
    let (reply, answer) = mpsc::sync_channel(1);
    (Job { words: words(query), limit: 8, deadline, ticket, partial: Arc::default(), reply }, answer)
}

/// A session on a stand-in index, with the given text for the places left out.
fn a_session(index: &Rc<Fake>, excluded: &str) -> Session<Rc<Fake>> {
    Session { index: Rc::clone(index), excluded: excluded.to_string() }
}

fn dead() -> Rc<Fake> {
    let mut fake = Fake::new(Vec::new());
    fake.fail = true;
    Rc::new(fake)
}

const ONE_PLACE: &str = " AND NOT SCOPE='file:C:/Users/someone/.cargo'";

/// A person could be told this for any failure of the index, whether the service says it is
/// running or not.
fn is_a_failure_of_the_index(error: &SearchError) -> bool {
    matches!(error, SearchError::Failed(_) | SearchError::Unavailable(_))
}

#[test]
fn search_errors_read_as_plain_sentences_without_a_step_or_a_code() {
    let errors = [
        SearchError::Replaced,
        SearchError::Busy,
        SearchError::TooSlow,
        SearchError::Unavailable("Windows Search is turned off, so files can't be searched.".to_string()),
        SearchError::Failed("Windows Search did not answer.".to_string()),
    ];
    for error in &errors {
        let text = error.to_string();
        assert!(text.ends_with('.') && !text.contains(['(', ')', '[', ']', ':']) && !text.contains("0x"), "{text}");
    }
    assert_eq!(SearchError::Unavailable("so it reads".to_string()).to_string(), "so it reads");
    assert_eq!(SearchError::Failed("so it reads".to_string()).to_string(), "so it reads");
    assert_eq!(SearchError::TooSlow.to_string(), "Windows Search took too long to answer.");
    assert_eq!(SearchError::Replaced.to_string(), "A newer search replaced this one.");
    assert_eq!(SearchError::Busy.to_string(), "The file search is busy. Try again in a moment.");
    // A proper error, for `?` and for `Box<dyn Error>`.
    let boxed: Box<dyn std::error::Error> = Box::new(SearchError::TooSlow);
    assert_eq!(boxed.to_string(), "Windows Search took too long to answer.");
}

#[test]
fn a_job_picked_up_after_its_time_is_answered_too_slow_and_not_dropped() {
    let fake = Rc::new(Fake::new(vec![row("notes a.txt")]));
    let mut session = Some(a_session(&fake, ""));
    let (job, answer) = a_job(a_pool().ticket(), "notes", Instant::now());
    serve(Message::Search(job), &mut session, &|| panic!("no connection is made for a job that is late"));
    assert_eq!(answer.try_recv(), Ok(Err(SearchError::TooSlow)));
    assert!(fake.asked.borrow().is_empty(), "the index was not asked anything");
    assert!(session.is_some(), "being late says nothing against the connection");
}

#[test]
fn a_job_that_was_overtaken_while_it_waited_is_answered_replaced_without_connecting() {
    let pool = a_pool();
    let old = pool.ticket();
    let _newer = pool.ticket();
    let (job, answer) = a_job(old, "notes", far());
    let mut session: Option<Session<Rc<Fake>>> = None;
    serve(Message::Search(job), &mut session, &|| panic!("no connection is made for a search nobody wants"));
    assert_eq!(answer.try_recv(), Ok(Err(SearchError::Replaced)));
    assert!(session.is_none());
}

#[test]
fn a_job_that_is_both_overtaken_and_late_is_answered_replaced_and_not_too_slow() {
    let pool = a_pool();
    let old = pool.ticket();
    let _newer = pool.ticket();
    let (job, answer) = a_job(old, "notes", Instant::now());
    let mut session: Option<Session<Rc<Fake>>> = None;
    serve(Message::Search(job), &mut session, &|| panic!("no connection is made for a search nobody wants"));
    assert_eq!(answer.try_recv(), Ok(Err(SearchError::Replaced)));
}

#[test]
fn a_later_round_that_fails_after_the_call_was_replaced_is_replaced_and_not_the_hits() {
    // 600 names start with the text, so the exact round follows; it is asked, the call is replaced
    // while it runs, and it fails. The hits of the first round are for words nobody wants any more.
    let mut fake = Fake::new((0..600).map(|i| row(&format!("notes {i:04}.txt"))).collect());
    fake.fail_round = Some(Round::Exact);
    let replaced = || fake.rounds().len() >= 2;
    let partial = Partial::default();
    let result = search_index(&fake, "", &words("notes"), 8, far(), &replaced, &partial);
    assert!(matches!(result, Err(Failure::Overtaken)), "{result:?}");
    // The same failure of a call that was not replaced is the hits of the first round (see above).
    let found = search_index(&fake, "", &words("notes"), 8, far(), &never, &Partial::default()).expect("the hits of the first round");
    assert_eq!(found.hits.len(), 8);
}

/// An index that takes a newer ticket while it works on a statement, and then fails it: a call that
/// is replaced while Windows fails it.
struct ReplacedWhileFailing<'a> {
    pool: &'a Pool,
    asked: Cell<usize>,
}

impl Index for ReplacedWhileFailing<'_> {
    fn run(&self, _round: Round, _sql: &str, _limits: &Limits, _stop: &dyn Fn() -> bool) -> Result<Read, Error> {
        self.asked.set(self.asked.get() + 1);
        let _newer = self.pool.ticket();
        Err(Error::from(windows::Win32::Foundation::E_FAIL))
    }
}

#[test]
fn a_call_replaced_while_its_statement_fails_is_replaced_and_no_step_of_the_ladder_is_spent_on_it() {
    let pool = a_pool();
    let index = ReplacedWhileFailing { pool: &pool, asked: Cell::new(0) };
    let open = || panic!("no new connection is made for a search nobody wants");
    let mut session = Some(Session { index, excluded: ONE_PLACE.to_string() });
    let (job, _answer) = a_job(pool.ticket(), "notes", far());
    assert_eq!(run_job(&mut session, &job, &open), Err(SearchError::Replaced));
    let session = session.expect("nothing says anything against the connection, which is kept");
    assert_eq!(session.index.asked.get(), 1, "the statement was not run again");
    assert_eq!(session.excluded, ONE_PLACE, "the list of places is not given up for a search nobody wants");
}

#[test]
fn a_call_replaced_while_the_connection_is_made_does_not_report_that_it_failed() {
    let pool = a_pool();
    let open = || {
        let _newer = pool.ticket();
        Err::<Session<Rc<Fake>>, _>(SearchError::Unavailable("Windows Search is turned off, so files can't be searched.".to_string()))
    };
    let mut session = None;
    let (job, _answer) = a_job(pool.ticket(), "notes", far());
    assert_eq!(run_job(&mut session, &job, &open), Err(SearchError::Replaced));
    assert!(session.is_none());
}

#[test]
fn a_failure_with_places_left_out_is_run_again_without_them_and_the_session_is_kept() {
    let mut fake = Fake::new(vec![row("notes a.txt")]);
    fake.fail_with_places = true;
    let fake = Rc::new(fake);
    let opened = Cell::new(0);
    let open = || {
        opened.set(opened.get() + 1);
        Ok(a_session(&fake, ONE_PLACE))
    };
    let mut session = None;
    let (job, _answer) = a_job(a_pool().ticket(), "notes", far());
    let hits = run_job(&mut session, &job, &open).expect("the second run answers");
    assert_eq!(names(&hits), ["notes a.txt"]);
    assert_eq!(opened.get(), 1, "the same session, not another connection");
    assert_eq!(session.as_ref().map(|s| s.excluded.as_str()), Some(""), "the list is cleared for the session");
    {
        let asked = fake.asked.borrow();
        assert!(asked[0].1.contains("NOT SCOPE"));
        assert!(asked[1..].iter().all(|(_, sql)| !sql.contains("NOT SCOPE")));
    }
    // The next search on the session asks without the places at once.
    let before = fake.asked.borrow().len();
    let (job, _answer) = a_job(a_pool().ticket(), "notes", far());
    run_job(&mut session, &job, &open).expect("an answer");
    assert!(fake.asked.borrow()[before..].iter().all(|(_, sql)| !sql.contains("NOT SCOPE")));
    assert_eq!(opened.get(), 1);
}

#[test]
fn a_kept_session_that_fails_is_replaced_and_the_search_run_again() {
    let old = dead();
    let good = Rc::new(Fake::new(vec![row("notes a.txt")]));
    let opened = Cell::new(0);
    let open = || {
        opened.set(opened.get() + 1);
        Ok(a_session(&good, ""))
    };
    let mut session = Some(a_session(&old, ""));
    let (job, _answer) = a_job(a_pool().ticket(), "notes", far());
    let hits = run_job(&mut session, &job, &open).expect("the new connection answers");
    assert_eq!(names(&hits), ["notes a.txt"]);
    assert_eq!((opened.get(), old.asked.borrow().len()), (1, 1));
    assert!(session.is_some_and(|s| Rc::ptr_eq(&s.index, &good)), "the new session is the one kept");
}

#[test]
fn a_session_just_made_that_fails_is_not_tried_again_on_another_connection() {
    let bad = dead();
    let opened = Cell::new(0);
    let open = || {
        opened.set(opened.get() + 1);
        Ok(a_session(&bad, ""))
    };
    let mut session = None;
    let (job, _answer) = a_job(a_pool().ticket(), "notes", far());
    let error = run_job(&mut session, &job, &open).expect_err("the failure");
    assert!(is_a_failure_of_the_index(&error), "{error:?}");
    assert_eq!((opened.get(), bad.asked.borrow().len()), (1, 1));
    assert!(session.is_none(), "a failed session is dropped, so the next search starts clean");
}

#[test]
fn a_kept_session_is_not_replaced_when_less_than_100_ms_remain() {
    let old = dead();
    let opened = Cell::new(0);
    let open = || {
        opened.set(opened.get() + 1);
        Ok(a_session(&old, ""))
    };
    let mut session = Some(a_session(&old, ""));
    let (job, _answer) = a_job(a_pool().ticket(), "notes", Instant::now() + RECONNECT_MIN / 2);
    let error = run_job(&mut session, &job, &open).expect_err("the failure");
    assert!(is_a_failure_of_the_index(&error), "{error:?}");
    assert_eq!((opened.get(), old.asked.borrow().len()), (0, 1));
    assert!(session.is_none());
}

#[test]
fn each_step_of_the_ladder_is_taken_once_and_then_the_failure_is_returned() {
    let (first, second) = (dead(), dead());
    let opened = Cell::new(0);
    let open = || {
        opened.set(opened.get() + 1);
        Ok(a_session(&second, ONE_PLACE))
    };
    let mut session = Some(a_session(&first, ONE_PLACE));
    let (job, _answer) = a_job(a_pool().ticket(), "notes", far());
    let error = run_job(&mut session, &job, &open).expect_err("the failure");
    assert!(is_a_failure_of_the_index(&error), "{error:?}");
    // The kept session: asked, then asked again without the places; the new one: asked once.
    assert_eq!((first.asked.borrow().len(), second.asked.borrow().len(), opened.get()), (2, 1, 1));
    assert!(session.is_none());
}

#[test]
fn the_ladder_starts_no_step_after_the_time_of_the_job_is_up() {
    // The statement takes longer than the job has, and then fails: nothing is run again.
    let mut slow = Fake::new(Vec::new());
    slow.fail = true;
    slow.lag = Duration::from_millis(80);
    let slow = Rc::new(slow);
    let open = || panic!("no connection is made after the time is up");
    let mut session = Some(a_session(&slow, ONE_PLACE));
    let (job, _answer) = a_job(a_pool().ticket(), "notes", Instant::now() + Duration::from_millis(40));
    let error = run_job(&mut session, &job, &open).expect_err("the failure");
    assert!(is_a_failure_of_the_index(&error), "{error:?}");
    assert_eq!(slow.asked.borrow().len(), 1);
    assert!(session.is_none());
}

#[test]
fn a_connection_made_after_the_time_is_up_is_kept_and_the_search_is_too_slow() {
    // The connection took the whole time of the job: the index is not asked, the connection is kept.
    let fake = Rc::new(Fake::new(vec![row("notes a.txt")]));
    let open = || {
        std::thread::sleep(Duration::from_millis(60));
        Ok(a_session(&fake, ""))
    };
    let mut session = None;
    let (job, _answer) = a_job(a_pool().ticket(), "notes", Instant::now() + Duration::from_millis(30));
    assert_eq!(run_job(&mut session, &job, &open), Err(SearchError::TooSlow));
    assert!(fake.asked.borrow().is_empty());
    assert!(session.is_some());
}

#[test]
fn a_failure_to_connect_is_passed_on_and_leaves_no_session() {
    let open = || Err::<Session<Rc<Fake>>, _>(SearchError::Unavailable("Windows Search is turned off, so files can't be searched.".to_string()));
    let mut session = None;
    let (job, _answer) = a_job(a_pool().ticket(), "notes", far());
    assert!(matches!(run_job(&mut session, &job, &open), Err(SearchError::Unavailable(_))));
    assert!(session.is_none());
}

#[test]
fn a_later_round_that_fails_after_hits_returns_them_through_the_job_and_drops_the_session() {
    let mut fake = Fake::new(vec![row("notes a.txt")]);
    fake.fail_round = Some(Round::Contains);
    let fake = Rc::new(fake);
    let open = || panic!("the session is kept for this search");
    let mut session = Some(a_session(&fake, ""));
    let (job, _answer) = a_job(a_pool().ticket(), "notes", far());
    let hits = run_job(&mut session, &job, &open).expect("the hits of the round that worked");
    assert_eq!(names(&hits), ["notes a.txt"]);
    assert!(session.is_none(), "dropped, since it cannot be told what was at fault");
    // Nothing was run again: that would have been the first round once more, and then its failure again.
    assert_eq!(fake.rounds(), [Round::Prefix, Round::Contains]);
}

#[test]
fn a_panic_in_a_job_is_answered_and_drops_the_session_in_a_build_that_unwinds() {
    // Release builds abort on a panic and never get here; debug and test builds do.
    let mut fake = Fake::new(Vec::new());
    fake.panics = true;
    let fake = Rc::new(fake);
    let mut session = Some(a_session(&fake, ""));
    let (job, answer) = a_job(a_pool().ticket(), "notes", far());
    serve(Message::Search(job), &mut session, &|| panic!("no new connection"));
    assert_eq!(answer.try_recv(), Ok(Err(SearchError::Failed("The file search failed unexpectedly.".to_string()))));
    assert!(session.is_none());
}

#[test]
fn a_panic_while_connecting_for_a_warm_up_does_not_end_the_worker() {
    let mut session: Option<Session<Rc<Fake>>> = None;
    serve(Message::Warm, &mut session, &|| panic!("the connection panicked"));
    assert!(session.is_none());
}

#[test]
fn a_warm_up_makes_the_session_once_and_keeps_it() {
    let fake = Rc::new(Fake::new(Vec::new()));
    let opened = Cell::new(0);
    let open = || {
        opened.set(opened.get() + 1);
        Ok(a_session(&fake, ""))
    };
    let mut session = None;
    serve(Message::Warm, &mut session, &open);
    serve(Message::Warm, &mut session, &open);
    assert_eq!((opened.get(), session.is_some()), (1, true));
    // A warm-up that cannot connect leaves no session and no noise.
    let mut none: Option<Session<Rc<Fake>>> = None;
    serve(Message::Warm, &mut none, &|| Err(SearchError::Unavailable("off".to_string())));
    assert!(none.is_none());
}

#[test]
fn places_with_a_hash_a_percent_or_a_replacement_character_are_not_sent() {
    let places: Vec<String> = ["C:/a#b", "C:/100%", "C:/a%41", "C:/bad\u{FFFD}name", "C:/fine", "C:/also fine (x86)"].iter().map(|p| p.to_string()).collect();
    assert_eq!(exclusion_clause(&places), " AND NOT SCOPE='file:C:/fine' AND NOT SCOPE='file:C:/also fine (x86)'");
}
