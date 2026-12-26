//! The guard runs unseen beside the shell. Whoever finds it in Task Manager, a person or a virus scanner, has only what the file says
//! about itself to go by, so it has to say something.

use std::fs;

/// What the file says under `key`, as Windows reads it: the key, a zero, the next place that divides by four, the words, a zero.
fn said(program: &[u8], key: &str) -> Option<String> {
    let name: Vec<u8> = format!("{key}\0").encode_utf16().flat_map(u16::to_le_bytes).collect();
    let after = program.windows(name.len()).position(|part| part == name)? + name.len();
    let (letters, _) = program.get(after.next_multiple_of(4)..)?.as_chunks::<2>();
    let words: Vec<u16> = letters.iter().map(|pair| u16::from_le_bytes(*pair)).take_while(|letter| *letter != 0).collect();
    String::from_utf16(&words).ok()
}

#[test]
fn the_guard_says_what_it_is() {
    let program = fs::read(env!("CARGO_BIN_EXE_wowos-guard")).expect("cargo builds the guard before this test");
    let says = |key| said(&program, key);
    assert_eq!(says("FileDescription").as_deref(), Some("WowOS Guard: gives the Windows taskbar back"));
    assert_eq!(says("ProductName").as_deref(), Some("WowOS"));
    assert_eq!(says("OriginalFilename").as_deref(), Some(wowos_shell::guard::EXE_NAME));
    assert_eq!(says("FileVersion").as_deref(), Some(env!("CARGO_PKG_VERSION")));
    assert_eq!(says("ProductVersion").as_deref(), Some(env!("CARGO_PKG_VERSION")));
}
