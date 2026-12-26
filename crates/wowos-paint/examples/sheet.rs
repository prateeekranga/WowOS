//! Draws pictures to be looked at, and measures how long drawing takes. It writes only into the folder it is given, as PNG.
//!
//!   sheet <folder> <width> <height> <designs> [seeds] [hue]
//!       One file for each design, set, light or dark, and seed: <design>-<set>-<light|dark>-<seed>.png
//!   sheet <folder> contact <cell width> <columns> <designs> [seeds] [hue]
//!       One file for each design, set, and light or dark, with all the seeds side by side (first seed top left, 16:10):
//!       contact-<design>-<set>-<light|dark>.png
//!   sheet time
//!       Draws every design without writing a file and says how long it took (the slowest set, by its fastest drawing), at 640 by 400 on
//!       one thread and at 1920 by 1200, 4K and 8K on all of them. Run it in a release build.
//!
//! <designs> is `all` or words, with a set after a colon where only that one is wanted: haze,ridges:rose. [seeds] is numbers or
//! ranges: 1,5,10-12 (default 1).

use wowos_paint::{Design, Order, Palette, Picture, designs};
use std::io::Write;
use std::ops::ControlFlow;
use std::time::Instant;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let number = |at: usize| args.get(at).and_then(|s| s.parse::<u32>().ok()).unwrap_or_else(|| usage());
    let threads = std::thread::available_parallelism().map_or(4, |n| n.get());
    match args.first().map(String::as_str) {
        Some("time") => time(threads),
        Some(folder) if args.get(1).map(String::as_str) == Some("contact") => {
            let hue = args.get(6).map_or(0, |s| s.parse().unwrap_or_else(|_| usage()));
            contact(folder, number(2), number(3) as usize, &wanted(args.get(4)), &seeds(args.get(5)), hue, threads);
        }
        Some(folder) if args.len() >= 4 => {
            let hue = args.get(5).map_or(0, |s| s.parse().unwrap_or_else(|_| usage()));
            let (width, height) = (number(1), number(2));
            for (design, palette) in wanted(args.get(3)) {
                for dark in [false, true] {
                    for &seed in &seeds(args.get(4)) {
                        let name = format!("{}-{}-{}-{seed}", design.word(), palette.word(), if dark { "dark" } else { "light" });
                        let order = Order { design, palette, dark, seed, hue, width, height };
                        let (bytes, took) = draw(&order, threads);
                        println!("{name}: {:.0} ms", took * 1000.0);
                        save(&format!("{folder}/{name}.png"), width, height, &bytes);
                    }
                }
            }
        }
        _ => usage(),
    }
}

fn usage() -> ! {
    eprintln!("{}", include_str!("sheet.rs").lines().take_while(|l| l.starts_with("//")).map(|l| &l[2..]).collect::<Vec<_>>().join("\n"));
    std::process::exit(2)
}

/// The designs and sets asked for.
fn wanted(arg: Option<&String>) -> Vec<(Design, Palette)> {
    let arg = arg.map_or("all", String::as_str);
    let mut list = Vec::new();
    for info in designs() {
        for part in arg.split(',') {
            let (word, set) = part.split_once(':').unwrap_or((part, ""));
            if word == "all" || word == info.word {
                list.extend(info.palettes.iter().filter(|p| set.is_empty() || p.word == set).map(|p| (info.design, p.palette)));
            }
        }
    }
    list
}

fn seeds(arg: Option<&String>) -> Vec<u32> {
    let mut list = Vec::new();
    for part in arg.map_or("1", String::as_str).split(',') {
        let (from, to) = part.split_once('-').unwrap_or((part, part));
        let (from, to): (u32, u32) = (from.parse().unwrap_or_else(|_| usage()), to.parse().unwrap_or_else(|_| usage()));
        list.extend(from..=to);
    }
    list
}

/// A whole picture, and the seconds it took.
fn draw(order: &Order, threads: usize) -> (Vec<u8>, f64) {
    let begun = Instant::now();
    let picture = Picture::new(order);
    let mut bytes = Vec::with_capacity(picture.width() as usize * picture.height() as usize * 3);
    picture.paint(threads, 32, |strip| {
        bytes.extend_from_slice(strip.bytes);
        ControlFlow::Continue(())
    });
    (bytes, begun.elapsed().as_secs_f64())
}

fn contact(folder: &str, cell: u32, columns: usize, wanted: &[(Design, Palette)], seeds: &[u32], hue: i16, threads: usize) {
    let (cell_high, gap) = (cell * 10 / 16, 6usize);
    let rows = seeds.len().div_ceil(columns);
    let (width, height) = (columns * (cell as usize + gap) + gap, rows * (cell_high as usize + gap) + gap);
    for &(design, palette) in wanted {
        for dark in [false, true] {
            // The colour of Settings' window, which the pictures are shown on.
            let mut sheet = vec![0xe8u8; width * height * 3];
            for (i, &seed) in seeds.iter().enumerate() {
                let order = Order { design, palette, dark, seed, hue, width: cell, height: cell_high };
                let (bytes, _) = draw(&order, threads);
                let (left, top) = (gap + (i % columns) * (cell as usize + gap), gap + (i / columns) * (cell_high as usize + gap));
                for (row, line) in bytes.chunks_exact(cell as usize * 3).enumerate() {
                    let at = ((top + row) * width + left) * 3;
                    sheet[at..at + line.len()].copy_from_slice(line);
                }
            }
            let name = format!("contact-{}-{}-{}", design.word(), palette.word(), if dark { "dark" } else { "light" });
            save(&format!("{folder}/{name}.png"), width as u32, height as u32, &sheet);
        }
    }
}

/// Times for every design: for each set, light and dark, the fastest of a few drawings (a computer that is busy with something else
/// makes single drawings slower, never faster), and of those the slowest set. Milliseconds to work out what is shared and to draw all.
fn time(threads: usize) {
    for (width, height, threads) in [(640, 400, 1), (1920, 1200, threads), (3840, 2160, threads), (7680, 4320, threads)] {
        println!("{width} by {height} on {threads} thread{}:", if threads == 1 { "" } else { "s" });
        // The first drawing of a program pays for tables that are made once, and the larger ones are slow enough to need fewer tries.
        let tries = if width > 3840 { 2 } else { 5 };
        for info in designs() {
            let (mut worst, mut ready) = (0.0f64, 0.0f64);
            for palette in &info.palettes {
                for dark in [false, true] {
                    let (mut best, mut made_in_best) = (f64::MAX, 0.0f64);
                    for _ in 0..tries {
                        let order = Order { design: info.design, palette: palette.palette, dark, seed: 1, hue: 0, width, height };
                        let begun = Instant::now();
                        let picture = Picture::new(&order);
                        let made = begun.elapsed().as_secs_f64();
                        picture.paint(threads, 32, |_| ControlFlow::Continue(()));
                        let all = begun.elapsed().as_secs_f64();
                        if all < best {
                            (best, made_in_best) = (all, made);
                        }
                    }
                    if best > worst {
                        (worst, ready) = (best, made_in_best);
                    }
                }
            }
            println!("  {:7} worst set {:6.0} ms, of which {:3.0} ms before the first row", info.word, worst * 1000.0, ready * 1000.0);
        }
    }
}

/// Writes a PNG whose data is not compressed: no dependency, and every viewer reads it.
fn save(path: &str, width: u32, height: u32, bgr: &[u8]) {
    fn crc(bytes: impl Iterator<Item = u8>, mut sum: u32) -> u32 {
        for byte in bytes {
            sum ^= u32::from(byte);
            for _ in 0..8 {
                sum = if sum & 1 == 1 { 0xedb8_8320 ^ (sum >> 1) } else { sum >> 1 };
            }
        }
        sum
    }
    let chunk = |out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]| {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(kind);
        out.extend_from_slice(data);
        out.extend_from_slice(&(!crc(kind.iter().chain(data).copied(), 0xffff_ffff)).to_be_bytes());
    };
    // Each row is a filter byte (none) and its pixels, red first.
    let mut raw = Vec::with_capacity((width as usize * 3 + 1) * height as usize);
    for line in bgr.chunks_exact(width as usize * 3) {
        raw.push(0);
        raw.extend(line.chunks_exact(3).flat_map(|p| [p[2], p[1], p[0]]));
    }
    let mut zlib = vec![0x78, 0x01];
    let (mut a, mut b) = (1u32, 0u32);
    for block in raw.chunks(65535).enumerate().map(|(i, block)| (raw.len() <= (i + 1) * 65535, block)) {
        zlib.push(u8::from(block.0));
        zlib.extend_from_slice(&(block.1.len() as u16).to_le_bytes());
        zlib.extend_from_slice(&(!(block.1.len() as u16)).to_le_bytes());
        zlib.extend_from_slice(block.1);
    }
    for &byte in &raw {
        a = (a + u32::from(byte)) % 65521;
        b = (b + a) % 65521;
    }
    zlib.extend_from_slice(&((b << 16) | a).to_be_bytes());
    let mut file = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut header = Vec::new();
    header.extend_from_slice(&width.to_be_bytes());
    header.extend_from_slice(&height.to_be_bytes());
    header.extend_from_slice(&[8, 2, 0, 0, 0]);
    chunk(&mut file, b"IHDR", &header);
    chunk(&mut file, b"IDAT", &zlib);
    chunk(&mut file, b"IEND", &[]);
    std::fs::File::create(path).and_then(|mut f| f.write_all(&file)).unwrap_or_else(|e| panic!("{path}: {e}"));
}
