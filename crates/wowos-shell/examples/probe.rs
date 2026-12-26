//! A command-line look at what the core sees. It changes nothing of the desktop. `icons` and `glass` write their pictures into the folder that is
//! named, and `hotkey` takes the keys for a moment and gives them back.
//!
//!   cargo run -p wowos-shell --example probe -- displays
//!   cargo run -p wowos-shell --example probe -- windows [listed]
//!   cargo run -p wowos-shell --example probe -- who <process id>
//!   cargo run -p wowos-shell --example probe -- watch 20
//!   cargo run -p wowos-shell --example probe -- icons <folder>
//!   cargo run -p wowos-shell --example probe -- glass <folder>
//!   cargo run -p wowos-shell --example probe -- taskbar
//!   cargo run -p wowos-shell --example probe -- hotkey Alt+Space
//!   cargo run -p wowos-shell --example probe -- files <query> [limit] [--twice] [--names]

use std::path::Path;
use std::time::{Duration, Instant};

use wowos_shell::com::ComGuard;
use wowos_shell::files::SearchError;
use wowos_shell::imaging::{self, Format};
use wowos_shell::tracker::{Snapshot, Tracker};
use wowos_shell::wallpaper::GlassSource;
use wowos_shell::{PxRect, displays, icons, runloop, wallpaper};
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};

fn print(snapshot: &Snapshot) {
    let front = &snapshot.front;
    println!(
        "front: {} | {:?} | maximized={} fullscreen={}",
        front.app_id.as_deref().unwrap_or("(desktop)"),
        front.title,
        front.maximized,
        front.fullscreen
    );
    for app in &snapshot.apps {
        println!(
            "  {}{}{}  [{}]",
            app.meta.name,
            if app.meta.elevated { " (elevated)" } else { "" },
            if app.attention { " (attention)" } else { "" },
            app.meta.id
        );
        for w in &app.windows {
            println!("      {:#x} {}{:?}", w.id, if w.minimized { "(min) " } else { "" }, w.title);
        }
    }
}

fn safe_name(text: &str) -> String {
    text.chars().map(|c| if c.is_ascii_alphanumeric() { c } else { '_' }).collect::<String>().chars().take(60).collect()
}

/// How long ago, in words that say nothing about what the file is.
fn age_text(seconds: i64) -> String {
    match seconds {
        s if s < 0 => "in the future".to_string(),
        s if s < 86_400 => "today".to_string(),
        s if s < 86_400 * 60 => format!("{} days", s / 86_400),
        s if s < 86_400 * 730 => format!("{} months", s / (86_400 * 30)),
        s => format!("{} years", s / (86_400 * 365)),
    }
}

/// `files <query> [limit] [--twice] [--names]`: asks Windows' own index for files and folders
/// whose name matches. Prints the time, the number of hits and, for each, only whether it is a
/// folder, its extension, whether opening it would run it, the length of its name and its age.
/// Names and paths are printed only with `--names`. `--twice` runs the same search again to show
/// the time with the connection warm. A search that fails prints what kind of failure it was
/// (`replaced`, `busy`, `too slow`, `unavailable` or `failed`) and the sentence a person would
/// be shown, which holds no step name, code, name or path.
fn files_command(args: &[String]) {
    let names = args.iter().any(|a| a == "--names");
    let twice = args.iter().any(|a| a == "--twice");
    let plain: Vec<&String> = args.iter().filter(|a| a.as_str() != "--names" && a.as_str() != "--twice").collect();
    let query = plain.first().map(|q| q.as_str()).unwrap_or("");
    let limit: usize = plain.get(1).and_then(|n| n.parse().ok()).unwrap_or(10);
    let words = wowos_shell::files::query_words(query);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let rounds = if twice { 2 } else { 1 };
    for round in 1..=rounds {
        let started = Instant::now();
        let result = wowos_shell::files::search(query, limit);
        let took = started.elapsed();
        let hits = match result {
            Ok(hits) => hits,
            Err(error) => {
                // The kind says what to do about it; the sentence is the one a person would read.
                let kind = match &error {
                    SearchError::Replaced => "replaced",
                    SearchError::Busy => "busy",
                    SearchError::TooSlow => "too slow",
                    SearchError::Unavailable(_) => "unavailable",
                    SearchError::Failed(_) => "failed",
                };
                println!("call {round}: {took:?}: {kind}: {error}");
                continue;
            }
        };
        let containing = hits.iter().filter(|h| words.iter().all(|w| h.name.to_lowercase().contains(w.as_str()))).count();
        let running = hits.iter().filter(|h| h.runs).count();
        println!("call {round}: {took:?}: {} hits, {} words used, {} names contain every word, {running} would run when opened", hits.len(), words.len(), containing);
        if round < rounds {
            continue;
        }
        for hit in &hits {
            let extension = if hit.ext.is_empty() { "-" } else { hit.ext.as_str() };
            let age = hit.modified.map(|m| age_text(now - m)).unwrap_or_else(|| "unknown".to_string());
            let kind = if hit.folder { "folder" } else { "file" };
            if names {
                println!("  {kind:<6} {age:>10}  {}  {}", hit.name, hit.path);
            } else {
                println!("  {kind:<6} ext={extension:<8} runs={:<5} name-length={:<3} age={age}", hit.runs, hit.name.chars().count());
            }
        }
    }
}

fn main() {
    // Without this Windows reports scaled-down coordinates.
    // SAFETY: called once at start-up before any window exists.
    let _ = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let _com = ComGuard::apartment();

    let args: Vec<String> = std::env::args().skip(1).collect();
    let command = args.first().map(String::as_str).unwrap_or("displays");

    match command {
        "displays" => {
            for d in displays::all() {
                println!("{} primary={} scale={} bounds={:?} work={:?}", d.id, d.primary, d.scale, d.bounds, d.work);
            }
        }
        "windows" => {
            // With `listed`, as the program does it once it has read the list of installed apps.
            if args.get(1).is_some_and(|word| word == "listed") {
                let apps = wowos_shell::catalog::installed();
                wowos_shell::apps::set_known(apps.iter().map(|app| app.id.clone()), wowos_shell::catalog::aliases(&apps));
            }
            let started = Instant::now();
            let tracker = Tracker::start(|_| {}).expect("tracker");
            println!("scan took {:?}", started.elapsed());
            print(&tracker.snapshot());
        }
        "who" => {
            // Which app the process with this id belongs to, once the list of installed apps is known.
            let pid = args.get(1).and_then(|n| n.parse().ok()).expect("a process id");
            let apps = wowos_shell::catalog::installed();
            wowos_shell::apps::set_known(apps.iter().map(|app| app.id.clone()), wowos_shell::catalog::aliases(&apps));
            let who = wowos_shell::apps::identify_process(pid);
            println!("id {} | name {:?}", who.id, wowos_shell::apps::display_name(who.aumid.as_deref(), who.exe.as_deref()));
        }
        "watch" => {
            let seconds: u64 = args.get(1).and_then(|s| s.parse().ok()).unwrap_or(15);
            let tracker = Tracker::start(|s| {
                println!("--- change");
                print(s);
            })
            .expect("tracker");
            print(&tracker.snapshot());
            runloop::run(Some(Duration::from_secs(seconds)));
        }
        "icons" => {
            let folder = args.get(1).expect("output folder");
            std::fs::create_dir_all(folder).expect("create folder");
            let tracker = Tracker::start(|_| {}).expect("tracker");
            for app in tracker.snapshot().apps {
                let started = Instant::now();
                match icons::app_icon(app.meta.aumid.as_deref(), app.meta.exe.as_deref(), 128) {
                    Some(png) => {
                        let file = Path::new(folder).join(format!("{}.png", safe_name(&app.meta.name)));
                        std::fs::write(&file, &png).expect("write");
                        println!("{:>8} bytes {:>5} ms  {}", png.len(), started.elapsed().as_millis(), file.display());
                    }
                    None => println!("no icon for {}", app.meta.id),
                }
            }
            for (name, address) in [("downloads", "shell:Downloads"), ("bin", "shell:RecycleBinFolder"), ("files", "shell:MyComputerFolder")] {
                match icons::item_icon(address, 128) {
                    Ok(png) => std::fs::write(Path::new(folder).join(format!("_{name}.png")), png).expect("write"),
                    Err(e) => println!("no icon for {address}: {e}"),
                }
            }
        }
        "glass" => {
            let folder = args.get(1).expect("output folder");
            std::fs::create_dir_all(folder).expect("create folder");
            let display = displays::primary().expect("a display");
            let wall = wallpaper::current(&[display.bounds]).expect("wallpaper").remove(0);
            println!("{wall:?}");
            let size = (display.bounds.width() as u32, display.bounds.height() as u32);
            let desktop = displays::around(&displays::all().iter().map(|d| d.bounds).collect::<Vec<_>>());
            let started = Instant::now();
            let glass = GlassSource::render(&wall, display.bounds, desktop);
            println!("render took {:?}", started.elapsed());
            let bar = PxRect::from_size(0, 0, size.0 as i32, display.px(28.0));
            let dock_height = display.px(141.0);
            let dock = PxRect::from_size(0, size.1 as i32 - dock_height, size.0 as i32, dock_height);
            let whole = PxRect::from_size(0, 0, size.0 as i32, size.1 as i32);
            for (name, rect) in [("bar", bar), ("dock", dock), ("whole", whole)] {
                let strip = glass.strip(rect, wowos_shell::model::Material::Frosted);
                let png = imaging::encode(&strip, false, Format::Png).expect("encode");
                std::fs::write(Path::new(folder).join(format!("{name}.png")), &png).expect("write");
                println!("{name}: {}x{} {} bytes brightness {:.3}", strip.width, strip.height, png.len(), glass.brightness(rect));
            }
        }
        "status" => {
            let started = Instant::now();
            let status = wowos_shell::status::read_once();
            println!("read took {:?}", started.elapsed());
            println!("battery    {:?}", status.battery);
            println!("network    kind={:?} bars={} internet={} name-length={}", status.network.kind, status.network.bars, status.network.internet, status.network.name.chars().count());
            println!("volume     {:?}", status.volume);
            println!("brightness {:?}", status.brightness);
            println!("language   {:?}", status.language);
            println!("media      {}", status.media.map_or("none".to_string(), |m| format!("playing={} app={:?} previous={} next={}", m.playing, m.app, m.can_previous, m.can_next)));
            println!("appearance {:?}", wowos_shell::appearance::read());
            println!("bin full   {}", wowos_shell::actions::bin_is_full());
        }
        "apps" => {
            let started = Instant::now();
            let apps = wowos_shell::catalog::installed();
            println!("{} apps in {:?}", apps.len(), started.elapsed());
            let by_path = apps.iter().filter(|a| a.id.contains('\\')).count();
            println!("{} known by program path, {} by registered id", by_path, apps.len() - by_path);
            for app in apps.iter().take(args.get(1).and_then(|n| n.parse().ok()).unwrap_or(12)) {
                println!("  {:<34} {}", app.name, app.id);
            }
            let stand = wowos_shell::catalog::aliases(&apps);
            let explorer = stand.iter().find(|(path, _)| path.ends_with(r"\explorer.exe"));
            println!("{} program paths stand for an app; File Explorer's stands for {explorer:?}", stand.len());
            let pins = wowos_shell::catalog::taskbar_pins();
            println!("{} taskbar pins:", pins.len());
            for pin in pins {
                println!("  {pin}");
            }
        }
        "taskbar" => {
            for line in wowos_shell::taskbar::describe() {
                println!("{line}");
            }
        }
        "guard" => {
            // Whether a guard is watching the process with this id.
            let pid = args.get(1).and_then(|text| text.parse().ok()).unwrap_or(0);
            println!("guard watching {pid}: {}", wowos_shell::guard::is_watching(pid));
        }
        "hotkey" => {
            // Claims the shortcut for an instant to learn whether another program holds it.
            let chord = args.get(1).map(String::as_str).unwrap_or("Alt+Space");
            match wowos_shell::keys::Hotkey::register(windows::Win32::Foundation::HWND::default(), 1, chord) {
                Some(hotkey) => {
                    hotkey.release();
                    println!("{chord}: free");
                }
                None => println!("{chord}: held by another program, or not a usable shortcut"),
            }
        }
        "files" => files_command(&args[1..]),
        other => eprintln!("unknown command: {other}"),
    }
}
