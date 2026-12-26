//! Writes into the guard what it is, for its properties in File Explorer and its line in Task Manager. The shell gets its own from
//! Tauri. The version comes from the workspace by itself. No company yet: the publisher has not been chosen.

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    tauri_winres::WindowsResource::new()
        .set("ProductName", "WowOS")
        .set("FileDescription", "WowOS Guard: gives the Windows taskbar back")
        .set("OriginalFilename", "wowos-guard.exe")
        .set("InternalName", "wowos-guard")
        .compile()
        .expect("the guard's name and version could not be written into it");
}
