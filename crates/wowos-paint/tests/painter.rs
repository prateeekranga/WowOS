//! What the program relies on, tested through the public interface only: the same bytes however a picture is cut, pictures held to numbers
//! written down, seeds that differ, light and dark that are what they say, any shape, keys, and a sink that stops.

use wowos_paint::{Design, MAX_SIDE, Order, Painted, Palette, Picture, VERSION, designs};
use std::ops::ControlFlow;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::time::Duration;

fn order(design: Design, palette: Palette, dark: bool, seed: u32, width: u32, height: u32) -> Order {
    Order { design, palette, dark, seed, hue: 0, width, height }
}

/// Every design with every one of its sets, light and dark: the pictures a person can choose.
fn every_choice() -> Vec<(Design, Palette, bool)> {
    designs().iter().flat_map(|d| d.palettes.iter().flat_map(|p| [false, true].map(|dark| (d.design, p.palette, dark)))).collect()
}

fn whole(order: &Order) -> Vec<u8> {
    let picture = Picture::new(order);
    let mut bytes = vec![0u8; picture.width() as usize * picture.height() as usize * 3];
    assert_eq!(picture.rows(0, &mut bytes), picture.height());
    bytes
}

/// The same bytes, drawn on all the processor's threads.
fn whole_fast(order: &Order) -> Vec<u8> {
    let picture = Picture::new(order);
    let mut bytes = Vec::with_capacity(picture.width() as usize * picture.height() as usize * 3);
    picture.paint(std::thread::available_parallelism().map_or(4, |n| n.get()), 16, |strip| {
        bytes.extend_from_slice(strip.bytes);
        ControlFlow::Continue(())
    });
    bytes
}

/// FNV-1a over the bytes: the same on every computer.
fn fnv(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325u64, |hash, &byte| (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3))
}

/// How bright a picture is as the eye sees it, 0 to 1: the sum that the program judges a wallpaper by (bytes are blue first).
fn brightness(bytes: &[u8]) -> f32 {
    let sum: f64 = bytes.chunks_exact(3).map(|p| 0.0722 * f64::from(p[0]) + 0.7152 * f64::from(p[1]) + 0.2126 * f64::from(p[2])).sum();
    (sum / (bytes.len() / 3) as f64 / 255.0) as f32
}

fn word(design: Design, palette: Palette, dark: bool) -> String {
    format!("{} {} {}", design.word(), palette.word(), if dark { "dark" } else { "light" })
}

/// Runs `work` on a thread of its own and fails if it takes more than `seconds`: a painter that hangs must fail a test, not stop it.
fn within<T: Send + 'static>(seconds: u64, work: impl FnOnce() -> T + Send + 'static) -> T {
    let (send, receive) = mpsc::channel();
    std::thread::spawn(move || send.send(work()).ok());
    receive.recv_timeout(Duration::from_secs(seconds)).unwrap_or_else(|_| panic!("did not finish within {seconds} s"))
}

#[test]
fn any_strips_and_any_number_of_threads_give_the_same_bytes() {
    // A size that no strip height divides, so that the last strip is shorter than the others.
    let (width, height) = (203, 131);
    for (design, palette, dark) in every_choice() {
        let order = order(design, palette, dark, 5, width, height);
        let expected = whole(&order);
        let picture = Picture::new(&order);
        for (threads, rows) in [(1, 1), (1, 32), (3, 7), (8, 32), (16, 5), (2, 131), (4, 1000), (0, 0)] {
            let mut bytes = Vec::new();
            let mut next = 0;
            let outcome = picture.paint(threads, rows, |strip| {
                assert_eq!(strip.first, next, "strips come in order and without gaps");
                assert!(strip.rows >= 1 && strip.bytes.len() == strip.rows as usize * width as usize * 3);
                next += strip.rows;
                bytes.extend_from_slice(strip.bytes);
                ControlFlow::Continue(())
            });
            assert_eq!(outcome, Painted::All);
            assert_eq!(next, height);
            assert!(bytes == expected, "{} differs with {threads} threads and strips of {rows} rows", word(design, palette, dark));
        }
        // Any rows, drawn in any order, by hand.
        let mut pieces = vec![0u8; expected.len()];
        let row = width as usize * 3;
        let mut start = 0;
        for take in [37usize, 1, 50, 43] {
            picture.rows(start as u32, &mut pieces[start * row..(start + take) * row]);
            start += take;
        }
        assert!(pieces == expected, "{} differs when drawn in pieces", word(design, palette, dark));
    }
}

#[test]
fn rows_draws_whole_rows_and_no_more_than_there_are() {
    let order = order(Design::Silk, Palette::Blue, false, 1, 10, 4);
    let picture = Picture::new(&order);
    let all = whole(&order);
    // Room for two and a half rows: two are drawn and the rest is left alone.
    let mut out = vec![7u8; 75];
    assert_eq!(picture.rows(1, &mut out), 2);
    assert_eq!(out[..60], all[30..90]);
    assert!(out[60..].iter().all(|&b| b == 7));
    // Room for more than is left, and a start beyond the end.
    let mut out = vec![0u8; 30 * 3];
    assert_eq!(picture.rows(3, &mut out), 1);
    assert_eq!(picture.rows(4, &mut out), 0);
    assert_eq!(picture.rows(u32::MAX, &mut out), 0);
    assert_eq!(picture.rows(0, &mut []), 0);
}

/// The bytes of a small picture of every design and set, light and dark, as numbers. They are written down so that a change of a formula is
/// noticed. When one is meant, raise `VERSION` in order.rs (kept pictures are then drawn again), and write these and `WRITTEN_FOR` anew.
const WRITTEN_FOR: u32 = 1;
const PICTURES: [(&str, u64); 42] = [
    ("haze blue light", 0x2cda9f426b11fedf),
    ("haze blue dark", 0xffd41c5400276dd6),
    ("haze rose light", 0x2fd497e49b03e129),
    ("haze rose dark", 0xc6ad5d106e59565d),
    ("haze green light", 0xe93a7f9cb43dd9d4),
    ("haze green dark", 0xa5a4269774e48692),
    ("haze violet light", 0xc94a85ab3ae42d23),
    ("haze violet dark", 0xf2d1647fbaa48698),
    ("ridges blue light", 0x75ab7876ea4d688e),
    ("ridges blue dark", 0x876f9ecc018ba65e),
    ("ridges rose light", 0x74dd6d206ae75eff),
    ("ridges rose dark", 0xecf33ae9edd6f72d),
    ("ridges green light", 0x3f14aaffe5530476),
    ("ridges green dark", 0x8d809fc3d65898df),
    ("silk blue light", 0x28dc56c1468476cc),
    ("silk blue dark", 0xea9fe35910f19784),
    ("silk rose light", 0x7c5abafda94338bf),
    ("silk rose dark", 0x95abf33491dd65f3),
    ("silk graphite light", 0xfa5b3ea9cc8f79a9),
    ("silk graphite dark", 0xebe4f2d61ad256cb),
    ("paper rose light", 0x354e98411b28e75d),
    ("paper rose dark", 0xa6171d488ae02141),
    ("paper green light", 0x5659d8c570b148c4),
    ("paper green dark", 0x24903758f0f8e4d3),
    ("paper blue light", 0xcf3137a081b5e199),
    ("paper blue dark", 0xd8e008c2d0fb0cd9),
    ("ribbons blue light", 0xf7d45529f4eeb544),
    ("ribbons blue dark", 0x149bbe696c49a948),
    ("ribbons green light", 0x6b5130fd0374c576),
    ("ribbons green dark", 0x96df97cbccc2d845),
    ("night blue light", 0x1e87cebb4de6b39d),
    ("night blue dark", 0xfbf2cc06f1db4f00),
    ("night violet light", 0x0099a27b2f489a6c),
    ("night violet dark", 0x9f51383133c35930),
    ("shallows blue light", 0xe8eaab31d70337e8),
    ("shallows blue dark", 0x40622ca0e9152167),
    ("shallows green light", 0x01af940b1407dc8a),
    ("shallows green dark", 0xfc2e4d7babf6abe8),
    ("sands sand light", 0x1e775ebd74e9e67c),
    ("sands sand dark", 0xf891e3133f326c44),
    ("sands rose light", 0x5afde9a6843f6c5b),
    ("sands rose dark", 0xe02bb080259a9c9e),
];

#[test]
fn the_pictures_are_the_ones_written_down() {
    let actual: Vec<(String, u64)> =
        every_choice().into_iter().map(|(d, p, dark)| (word(d, p, dark), fnv(&whole(&order(d, p, dark, 7, 160, 100))))).collect();
    let table: String = actual.iter().map(|(name, hash)| format!("    (\"{name}\", {hash:#018x}),\n")).collect();
    let said = format!("the painter's version is {VERSION} and these numbers were written for {WRITTEN_FOR}: write them anew:\n{table}");
    assert_eq!(VERSION, WRITTEN_FOR, "{said}");
    let same = actual.len() == PICTURES.len() && actual.iter().zip(PICTURES).all(|(a, w)| a.0 == w.0 && a.1 == w.1);
    assert!(same, "a picture is not what it was. If a formula was changed on purpose, raise VERSION and write these:\n{table}");
}

/// The digest of three bands of a picture: its top eight rows, sixteen from the middle and its last eight. Whole pictures of 4K and 8K are
/// too large to draw in every test run, and a formula that changes anything changes these bands too.
fn bands(order: &Order) -> u64 {
    let picture = Picture::new(order);
    let (width, height) = (picture.width() as usize, picture.height());
    let mut bytes = Vec::new();
    for (first, rows) in [(0, 8), (height / 2 - 8, 16), (height - 8, 8)] {
        let mut part = vec![0u8; rows as usize * width * 3];
        assert_eq!(picture.rows(first, &mut part), rows);
        bytes.extend(part);
    }
    fnv(&bytes)
}

/// The pictures that the four designs were chosen by, at the sizes they were shown in: design, set, dark, seed, width, height, and the
/// digest of their bands. Those pictures were compared with the painter byte for byte when these numbers were written, so a change here
/// is a change in what was chosen. If one is meant, raise `VERSION` and write these anew.
const SHOWN: [(Design, Palette, bool, u32, u32, u32, u64); 5] = [
    (Design::Haze, Palette::Blue, true, 3, 3840, 2160, 0x0c8c_716d_7789_0940),
    (Design::Ridges, Palette::Blue, false, 1, 3840, 2160, 0xc69b_8e8c_4a2a_5257),
    (Design::Silk, Palette::Graphite, true, 2, 3840, 2160, 0x6caa_bc13_2728_f857),
    (Design::Paper, Palette::Rose, false, 5, 3840, 2160, 0x47c2_b975_d84b_de2e),
    (Design::Ridges, Palette::Rose, true, 2, 7680, 4320, 0x53b2_083f_444f_2611),
];

#[test]
fn the_pictures_the_person_was_shown_are_the_ones_they_were() {
    for (design, palette, dark, seed, width, height, written) in SHOWN {
        let actual = bands(&order(design, palette, dark, seed, width, height));
        let name = word(design, palette, dark);
        assert_eq!(actual, written, "{name} seed {seed} at {width} by {height} is not the picture that was shown: it is {actual:#018x}");
    }
}

#[test]
fn a_hue_turns_the_colours_and_a_whole_turn_changes_nothing() {
    for info in designs() {
        let base = order(info.design, info.palettes[0].palette, false, 3, 96, 60);
        let turned = |hue: i16| whole(&Order { hue, ..base });
        let name = info.word;
        assert!(turned(0) != turned(40), "{name}: a turn of 40 changes nothing");
        assert!(turned(40) != turned(-40), "{name}: turns of 40 and -40 are the same");
        assert!(turned(0) == turned(360) && turned(40) == turned(-320) && turned(-180) == turned(180), "{name}: a whole turn changes the picture");
        // The brightness stays: a hue is turned, not lightened.
        assert!((brightness(&turned(0)) - brightness(&turned(120))).abs() < 0.03, "{name}: a turn of 120 lightens or darkens");
    }
}

#[test]
fn a_new_seed_draws_another_picture() {
    for (design, palette, dark) in every_choice() {
        let pictures: Vec<Vec<u8>> = (1..=10).map(|seed| whole(&order(design, palette, dark, seed, 128, 80))).collect();
        for a in 0..pictures.len() {
            for b in a + 1..pictures.len() {
                // Not a few pixels apart: about a tenth of the bytes at least, and by a few steps on the average.
                let (mut differing, mut total) = (0usize, 0u64);
                for (x, y) in pictures[a].iter().zip(&pictures[b]) {
                    differing += usize::from(x != y);
                    total += u64::from(x.abs_diff(*y));
                }
                let name = word(design, palette, dark);
                assert!(differing * 10 > pictures[a].len(), "{name}: seeds {} and {} are nearly the same picture", a + 1, b + 1);
                assert!(total as f64 / pictures[a].len() as f64 > 1.0, "{name}: seeds {} and {} differ by too little", a + 1, b + 1);
            }
        }
    }
}

#[test]
fn light_pictures_are_light_and_dark_ones_dark() {
    // The least and the most, by design, over seeds 1 to 12 on the sheet, with room on both sides.
    let bounds = |design: Design, dark: bool| match (design, dark) {
        (Design::Haze, false) => (0.68, 0.92),
        (Design::Haze, true) => (0.15, 0.48),
        (Design::Ridges, false) => (0.55, 0.75),
        (Design::Ridges, true) => (0.10, 0.28),
        (Design::Silk, false) => (0.78, 0.95),
        (Design::Silk, true) => (0.20, 0.42),
        (Design::Paper, false) => (0.42, 0.78),
        (Design::Paper, true) => (0.10, 0.40),
        (Design::Ribbons, false) => (0.76, 0.93),
        (Design::Ribbons, true) => (0.12, 0.33),
        (Design::Night, false) => (0.70, 0.83),
        (Design::Night, true) => (0.09, 0.23),
        (Design::Shallows, false) => (0.69, 0.88),
        (Design::Shallows, true) => (0.12, 0.28),
        (Design::Sands, false) => (0.76, 0.92),
        (Design::Sands, true) => (0.09, 0.25),
    };
    for (design, palette, dark) in every_choice() {
        let (least, most) = bounds(design, dark);
        for seed in 1..=12 {
            let light = brightness(&whole(&order(design, palette, false, seed, 160, 100)));
            let shade = brightness(&whole(&order(design, palette, true, seed, 160, 100)));
            let name = word(design, palette, dark);
            let own = if dark { shade } else { light };
            assert!((least..=most).contains(&own), "{name} seed {seed} has the brightness {own}, not between {least} and {most}");
            assert!(light > shade + 0.15, "{name} seed {seed}: the light picture ({light}) is not clearly lighter than the dark ({shade})");
        }
    }
}

/// How bright the strips of a picture are that the menu bar and the dock lie over: the top 3.5 percent, and the middle half of the lowest
/// 12 percent. The glass of the program judges the colour of its text on those, with a gap between 0.54 and 0.62 in which it keeps what it had.
fn behind_the_bar_and_the_dock(order: &Order) -> (f32, f32) {
    let bytes = whole(order);
    let (width, height) = (order.width as usize, order.height as usize);
    let (bar_rows, dock_rows) = (((height as f32 * 0.035).ceil() as usize).max(1), ((height as f32 * 0.12).ceil() as usize).max(1));
    let bar = &bytes[..bar_rows * width * 3];
    let mut dock = Vec::new();
    for y in height - dock_rows..height {
        dock.extend_from_slice(&bytes[(y * width + width / 4) * 3..(y * width + width - width / 4) * 3]);
    }
    (brightness(bar), brightness(&dock))
}

#[test]
fn the_strips_behind_the_bar_and_the_dock_are_never_where_the_text_colour_cannot_decide() {
    // Over three shapes (16:10, 21:9, upright) and five seeds, with room on both sides of the gap of the glass. Only the gap is tested, not the
    // side: a dark ridge may lie low in a light picture, and then light text on the dock is the right answer.
    for (design, palette, dark) in every_choice() {
        for (width, height) in [(240, 150), (315, 135), (135, 240)] {
            for seed in 1..=5 {
                let (bar, dock) = behind_the_bar_and_the_dock(&order(design, palette, dark, seed, width, height));
                for (name, level) in [("menu bar", bar), ("dock", dock)] {
                    let said = format!("{} seed {seed} at {width} by {height}: behind the {name} it is {level:.3}", word(design, palette, dark));
                    assert!(!(0.52..=0.64).contains(&level), "{said}, in the gap where the text colour is kept as it was");
                }
            }
        }
    }
}

#[test]
fn a_small_picture_shows_the_same_as_a_large_one() {
    // 960 by 600 drawn, shrunk to 320 by 200 by averaging 3 by 3 pixels, and set beside what is drawn at 320 by 200.
    for (design, palette, dark) in every_choice() {
        let large = whole_fast(&order(design, palette, dark, 2, 960, 600));
        let small = whole(&order(design, palette, dark, 2, 320, 200));
        let mut sum = 0u64;
        for y in 0..200usize {
            for x in 0..320usize {
                for c in 0..3 {
                    let mut total = 0u32;
                    for (dy, dx) in (0..3).flat_map(|dy| (0..3).map(move |dx| (dy, dx))) {
                        total += u32::from(large[((y * 3 + dy) * 960 + x * 3 + dx) * 3 + c]);
                    }
                    sum += u64::from((total as f32 / 9.0).round() as u32).abs_diff(u64::from(small[(y * 320 + x) * 3 + c]));
                }
            }
        }
        let mean = sum as f64 / (320.0 * 200.0 * 3.0);
        // Edges of paper and firs differ by a part of a step of the shrinking; soft pictures by almost nothing.
        let allowed = if matches!(design, Design::Haze | Design::Silk) { 1.0 } else { 3.0 };
        assert!(mean < allowed, "{}: the small picture differs from the large one by {mean:.2} steps", word(design, palette, dark));
    }
}

#[test]
fn any_shape_from_one_pixel_to_the_largest_draws() {
    let shapes: [(u32, u32); 12] =
        [(1, 1), (2, 1), (1, 2), (1, 8192), (8192, 1), (3, 8192), (8192, 2), (7, 5), (640, 4), (4, 640), (3840, 100), (100, 3840)];
    // A picture that is thousands of times longer than it is wide has a grid of its own, which costs time: the first set of each design.
    for info in designs() {
        for dark in [false, true] {
            for (width, height) in shapes {
                let picture = Picture::new(&order(info.design, info.palettes[0].palette, dark, 9, width, height));
                assert_eq!((picture.width(), picture.height()), (width, height));
                let mut rows = 0;
                // Not a pixel that is not a number: drawing checks that in a development build, and every row is drawn here.
                picture.paint(4, 64, |strip| {
                    rows += strip.rows;
                    ControlFlow::Continue(())
                });
                assert_eq!(rows, height, "{} at {width} by {height}", info.word);
            }
        }
    }
}

#[test]
fn the_largest_pictures_start_and_end_and_a_size_of_nothing_is_one_pixel() {
    for design in Design::ALL {
        // 8192 by 8192 is 200 MB: its first and its last row are drawn and not all of it.
        let big = Picture::new(&order(design, Palette::Blue, false, 1, MAX_SIDE, MAX_SIDE));
        let mut line = vec![0u8; MAX_SIDE as usize * 3];
        assert_eq!(big.rows(0, &mut line), 1);
        assert_eq!(big.rows(MAX_SIDE - 1, &mut line), 1);
        assert_eq!(big.rows(MAX_SIDE, &mut line), 0);
        // Beyond it, the picture is drawn at the largest size and says so.
        let over = Picture::new(&order(design, Palette::Blue, false, 1, u32::MAX, 7));
        assert_eq!((over.width(), over.height()), (MAX_SIDE, 7));
        let none = Picture::new(&order(design, Palette::Blue, false, 1, 0, 0));
        assert_eq!((none.width(), none.height()), (1, 1));
        assert!(whole(&order(design, Palette::Blue, false, 1, 0, 0)).len() == 3);
    }
}

#[test]
fn the_extremes_of_every_number_draw() {
    for (design, palette, dark) in every_choice() {
        for seed in [0, u32::MAX, 0x8000_0000] {
            for hue in [i16::MIN, -1, 179, i16::MAX] {
                let order = Order { design, palette, dark, seed, hue, width: 48, height: 30 };
                assert_eq!(whole(&order).len(), 48 * 30 * 3);
            }
        }
    }
}

#[test]
fn a_set_that_a_design_does_not_have_is_drawn_as_its_first() {
    for info in designs() {
        let first = info.palettes[0].palette;
        for palette in Palette::ALL {
            let wanted = order(info.design, palette, false, 4, 64, 40);
            let has = info.palettes.iter().any(|p| p.palette == palette);
            let expected = if has { palette } else { first };
            assert!(whole(&wanted) == whole(&order(info.design, expected, false, 4, 64, 40)), "{} {}", info.word, palette.word());
            assert_eq!(wanted.key() == order(info.design, first, false, 4, 64, 40).key(), !has || palette == first);
        }
    }
}

#[test]
fn designs_say_what_there_is() {
    let table: Vec<(&str, Vec<&str>)> = designs().iter().map(|d| (d.word, d.palettes.iter().map(|p| p.word).collect())).collect();
    assert_eq!(
        table,
        [
            ("haze", vec!["blue", "rose", "green", "violet"]),
            ("ridges", vec!["blue", "rose", "green"]),
            ("silk", vec!["blue", "rose", "graphite"]),
            ("paper", vec!["rose", "green", "blue"]),
            ("ribbons", vec!["blue", "green"]),
            ("night", vec!["blue", "violet"]),
            ("shallows", vec!["blue", "green"]),
            ("sands", vec!["sand", "rose"]),
        ]
    );
    // Nothing waits: the person has judged all eight. A design that waits is drawn, and nobody can choose it.
    let waiting: [Design; 0] = [];
    for info in designs() {
        assert_eq!(info.offered, !waiting.contains(&info.design), "{}", info.word);
        assert_eq!(Design::from_word(info.word), Some(info.design));
        assert_eq!(info.design.word(), info.word);
        for set in &info.palettes {
            assert_eq!(Palette::from_word(set.word), Some(set.palette));
            for colours in [&set.light, &set.dark] {
                assert!((3..=5).contains(&colours.len()), "{} {} has {} colours for a disc", info.word, set.word, colours.len());
                assert!(colours.iter().all(|&c| c <= 0x00ff_ffff));
            }
            // The light version of a set is lighter than its dark one on the discs as well.
            let mean = |c: &[u32]| c.iter().map(|&c| (c >> 16 & 255) + (c >> 8 & 255) + (c & 255)).sum::<u32>() as f32 / (3 * c.len()) as f32;
            assert!(mean(&set.light) > mean(&set.dark) + 40.0, "{} {}", info.word, set.word);
        }
    }
    assert_eq!(Design::from_word("waves"), None);
    assert_eq!(Palette::from_word("gold"), None);
}

#[test]
fn keys_are_the_numbers_written_down() {
    let order = |design, palette, dark, seed, hue, width, height| Order { design, palette, dark, seed, hue, width, height };
    let keys = [
        (order(Design::Ridges, Palette::Rose, true, 12, -30, 1920, 1200), 0xa6b9_4214_ee61_65d4u64),
        (order(Design::Haze, Palette::Blue, false, 1, 0, 1, 1), 0x5eff_fca7_c5b2_8546),
        (order(Design::Paper, Palette::Green, false, u32::MAX, 179, 3840, 2160), 0xa1a7_e704_594d_9ade),
        (order(Design::Silk, Palette::Graphite, true, 0, -180, 8192, 8192), 0x14ed_23b1_c7a7_0382),
    ];
    let actual: Vec<u64> = keys.iter().map(|(order, _)| order.key()).collect();
    let table: String = actual.iter().map(|key| format!("    {key:#018x},\n")).collect();
    assert!(actual.iter().zip(&keys).all(|(key, (_, written))| key == written), "keys are not the ones written down (version {VERSION}):\n{table}");
}

#[test]
fn a_key_names_the_picture_and_only_that() {
    let base = Order { design: Design::Haze, palette: Palette::Rose, dark: false, seed: 5, hue: 10, width: 1920, height: 1080 };
    let changed = [
        Order { design: Design::Silk, ..base },
        Order { palette: Palette::Green, ..base },
        Order { dark: true, ..base },
        Order { seed: 6, ..base },
        Order { hue: 11, ..base },
        Order { width: 1921, ..base },
        Order { height: 1081, ..base },
    ];
    let mut keys: Vec<u64> = changed.iter().map(Order::key).collect();
    keys.push(base.key());
    keys.sort_unstable();
    keys.dedup();
    assert_eq!(keys.len(), 8, "each part of the order is in the key");
    // Orders that draw the very same picture have the same key, so that the picture is found again under it.
    assert_eq!(Order { hue: 370, ..base }.key(), base.key());
    assert_eq!(Order { width: u32::MAX, ..base }.key(), Order { width: MAX_SIDE, ..base }.key());
    assert_eq!(Order { width: 0, height: 0, ..base }.key(), Order { width: 1, height: 1, ..base }.key());
    // Seeds in a row do not give keys in a row: a key becomes a file name, and the names should not sort the pictures.
    let near: Vec<u64> = (0..64).map(|seed| Order { seed, ..base }.key()).collect();
    assert!(near.windows(2).all(|w| w[0].abs_diff(w[1]) > 1 << 40));
}

#[test]
fn a_stopped_sink_ends_all_threads() {
    for threads in [1, 2, 8] {
        let started = std::sync::Arc::new(AtomicUsize::new(0));
        let count = started.clone();
        let (outcome, given) = within(60, move || {
            let picture = Picture::new(&order(Design::Paper, Palette::Rose, false, 1, 600, 3000));
            let mut given = 0;
            let outcome = picture.paint_with(
                threads,
                8,
                &|| {
                    count.fetch_add(1, Ordering::SeqCst);
                },
                |strip| {
                    assert_eq!(strip.first, given * 8);
                    given += 1;
                    if given == 3 { ControlFlow::Break(()) } else { ControlFlow::Continue(()) }
                },
            );
            (outcome, given)
        });
        // paint has returned, and it returns only when every thread it started has ended.
        assert_eq!((outcome, given), (Painted::Stopped, 3), "with {threads} threads");
        assert_eq!(started.load(Ordering::SeqCst), threads, "every thread began and none was left over");
    }
}

#[test]
fn a_sink_that_stops_at_once_costs_almost_nothing() {
    // The same picture drawn to the end and drawn until the sink stops at the first strip. The threads leave after the strips they have begun,
    // so stopping costs a few strips of 2048 rows, whatever the speed of the computer. A fixed time would pass on a fast one with threads
    // that went on drawing.
    let (stopped, whole, outcome) = within(120, || {
        let picture = Picture::new(&order(Design::Paper, Palette::Blue, false, 1, 4096, 2048));
        // The quickest of three: a computer that is busy with other work can keep a thread from starting for a long moment, once.
        let (mut stopped, mut outcome) = (Duration::MAX, Painted::All);
        for _ in 0..3 {
            let begun = std::time::Instant::now();
            outcome = picture.paint(4, 16, |_| ControlFlow::Break(()));
            stopped = stopped.min(begun.elapsed());
        }
        let begun = std::time::Instant::now();
        picture.paint(4, 16, |_| ControlFlow::Continue(()));
        (stopped, begun.elapsed(), outcome)
    });
    assert_eq!(outcome, Painted::Stopped);
    assert!(stopped * 4 < whole, "stopping took {stopped:?} and drawing it all {whole:?}");
}

#[test]
fn a_sink_that_panics_does_not_leave_threads_waiting() {
    let finished = within(60, || {
        let picture = Picture::new(&order(Design::Silk, Palette::Blue, false, 2, 300, 900));
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            picture.paint(4, 4, |strip| {
                assert!(strip.first < 40, "a sink that panics on its eleventh strip");
                ControlFlow::Continue(())
            })
        }));
        result.is_err()
    });
    assert!(finished, "the panic reached the caller, after every thread had left");
}

#[test]
fn a_number_of_threads_beyond_reason_is_cut_to_64() {
    let picture = Picture::new(&order(Design::Silk, Palette::Blue, false, 1, 64, 300));
    let started = AtomicUsize::new(0);
    let mut rows = 0;
    let outcome = picture.paint_with(
        usize::MAX,
        1,
        &|| {
            started.fetch_add(1, Ordering::SeqCst);
        },
        |strip| {
            rows += strip.rows;
            ControlFlow::Continue(())
        },
    );
    assert_eq!((outcome, rows), (Painted::All, 300));
    assert_eq!(started.load(Ordering::SeqCst), 64);
}

#[test]
fn threads_start_with_the_callers_hook() {
    // The caller lowers the priority of the drawing threads here: the hook runs once on each of them, before any row.
    let on_start = AtomicUsize::new(0);
    let picture = Picture::new(&order(Design::Ridges, Palette::Blue, false, 1, 200, 100));
    let mut rows = 0;
    picture.paint_with(
        3,
        10,
        &|| {
            on_start.fetch_add(1, Ordering::SeqCst);
        },
        |strip| {
            rows += strip.rows;
            ControlFlow::Continue(())
        },
    );
    assert_eq!(rows, 100);
    assert_eq!(on_start.load(Ordering::SeqCst), 3);
}
