//! The colour that lies around each place of a wallpaper, for dark glass over something very bright.
//!
//! Dark glass holds what is under it at a brightness (`glass_steps.rs`). A pixel that is much brighter than that has hardly any colour of its own
//! left to show: a pale sun in an orange glow becomes a flat grey disc, as bright as the glow around it. Seen through real dark glass it would be
//! one with its glow. So such a pixel takes its colour from what lies around it, and only its colour: the brightness still ends at the limit.
//!
//! What lies around is some forty means along the longer side of a copy of the wallpaper, each smoothed with the ones beside it, and between
//! them it is mixed evenly. They belong to the display and not to a piece of glass, so the menu bar and a panel below it see the same colour at the
//! same place. A very bright pixel counts less in them than a dimmer one, or the sun would be a part of its own surroundings; where all is bright, as
//! in a large cloud, that changes nothing, and the cloud stays white. They are four bytes each: some four kilobytes for a display, and never more
//! than 6400 bytes.
//!
//! The pages do the same sums for the stage (`ui/src/lib/glass/around.ts`), and `glass_around_cases.json` holds the two to the same whole numbers.
//! Where a value lies on the edge between two whole numbers, which the cases leave out, the two may be one step apart.

use crate::imaging::Image;

/// How many means there are along the longer side of a picture.
const CELLS: u64 = 40;
/// Whole weights of brightness that add up to 256, near those of WCAG luminance: red, green, blue.
const WEIGHTS: [u32; 3] = [54, 183, 19];

/// The means of one picture.
#[derive(Clone, Debug, PartialEq)]
pub struct Around {
    columns: usize,
    rows: usize,
    /// Red, green, blue, and the grey that has the luminance of the three. Row by row.
    cells: Vec<[u8; 4]>,
}

/// How much a pixel counts in a mean, from 256 for one that is at most half as bright as white down to 31 for white.
fn weight([r, g, b]: [u8; 3]) -> u64 {
    let bright = (WEIGHTS[0] * u32::from(r) + WEIGHTS[1] * u32::from(g) + WEIGHTS[2] * u32::from(b)) >> 8;
    u64::from(256 - ((bright.saturating_sub(128) * 227) >> 7))
}

/// Where cell `at` of `count` along a side of `size` pixels begins.
fn edge(at: usize, size: usize, count: usize) -> usize {
    at * size / count
}

impl Around {
    /// The means of a picture. None for one without pixels.
    pub fn of(image: &Image) -> Option<Around> {
        let (width, height) = (image.width as usize, image.height as usize);
        if width == 0 || height == 0 {
            return None;
        }
        let (long, short) = (width.max(height) as u64, width.min(height) as u64);
        let more = CELLS.min(long);
        let fewer = ((2 * CELLS * short + long) / (2 * long)).clamp(1, short);
        let (columns, rows) = if width >= height { (more as usize, fewer as usize) } else { (fewer as usize, more as usize) };
        // Every pixel once: what it weighs, and its colours by that weight.
        let mut sums = vec![[0u64; 4]; columns * rows];
        for row in 0..rows {
            for y in edge(row, height, rows)..edge(row + 1, height, rows) {
                let line = &image.bgra[y * width * 4..(y + 1) * width * 4];
                for column in 0..columns {
                    let sum = &mut sums[row * columns + column];
                    for pixel in line[edge(column, width, columns) * 4..edge(column + 1, width, columns) * 4].chunks_exact(4) {
                        let weight = weight([pixel[2], pixel[1], pixel[0]]);
                        sum[0] += u64::from(pixel[2]) * weight;
                        sum[1] += u64::from(pixel[1]) * weight;
                        sum[2] += u64::from(pixel[0]) * weight;
                        sum[3] += weight;
                    }
                }
            }
        }
        // Each with the ones beside it, 1 2 1 across and 1 2 1 down; past the edge lies the edge again.
        let mut cells = Vec::with_capacity(sums.len());
        for row in 0..rows {
            for column in 0..columns {
                let mut sum = [0u64; 4];
                for (y, down) in [(row.saturating_sub(1), 1), (row, 2), ((row + 1).min(rows - 1), 1)] {
                    for (x, across) in [(column.saturating_sub(1), 1), (column, 2), ((column + 1).min(columns - 1), 1)] {
                        for (to, from) in sum.iter_mut().zip(sums[y * columns + x]) {
                            *to += from * down * across;
                        }
                    }
                }
                let mean = |channel: usize| ((sum[channel] + sum[3] / 2) / sum[3]) as u8;
                let rgb = [mean(0), mean(1), mean(2)];
                cells.push([rgb[0], rgb[1], rgb[2], (crate::glass_steps::grey_of(rgb) * 255.0).round() as u8]);
            }
        }
        Some(Around { columns, rows, cells })
    }

    /// The part of the picture that begins at (`x`, `y`) and is `width` by `height` large, each as a share of the picture from 0 to 1. It may reach
    /// beyond the picture, where its edge goes on.
    pub fn part(&self, x: f64, y: f64, width: f64, height: f64) -> Part<'_> {
        Part { around: self, x, y, width, height }
    }

    /// The bytes that the means take.
    pub fn bytes(&self) -> usize {
        self.cells.len() * 4
    }
}

/// What lies around the places of one piece of a wallpaper: the piece that a picture was cut from.
#[derive(Clone, Copy, Debug)]
pub struct Part<'a> {
    around: &'a Around,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// A place between two means: the first, the second, and how much of the second, from 0 to 256.
type Between = (usize, usize, u32);

/// Where `count` pixels lie that divide the part from `start` on that is `length` long, both as shares of a side with this many cells.
fn places(start: f64, length: f64, count: usize, cells: usize) -> Vec<Between> {
    let last = cells - 1;
    (0..count)
        .map(|at| {
            let place = ((start + (at as f64 + 0.5) * length / count as f64) * cells as f64 - 0.5).clamp(0.0, last as f64);
            let first = place.floor() as usize;
            (first, (first + 1).min(last), ((place - first as f64) * 256.0 + 0.5).floor() as u32)
        })
        .collect()
}

impl Part<'_> {
    /// The places of the columns and of the rows of a picture of `width` by `height` pixels that shows this part.
    pub(crate) fn places(&self, width: usize, height: usize) -> (Vec<Between>, Vec<Between>) {
        (places(self.x, self.width, width, self.around.columns), places(self.y, self.height, height, self.around.rows))
    }

    /// One row of means as they are at a row of the picture, in 256ths.
    pub(crate) fn row(&self, (first, second, down): Between, line: &mut Vec<[u32; 4]>) {
        let columns = self.around.columns;
        let (above, below) = (&self.around.cells[first * columns..(first + 1) * columns], &self.around.cells[second * columns..(second + 1) * columns]);
        line.clear();
        line.extend(above.iter().zip(below).map(|(a, b)| std::array::from_fn(|c| u32::from(a[c]) * (256 - down) + u32::from(b[c]) * down)));
    }

    /// The colour around one column of such a row.
    pub(crate) fn at(line: &[[u32; 4]], (first, second, across): Between) -> [u8; 4] {
        let (a, b) = (&line[first], &line[second]);
        std::array::from_fn(|c| ((a[c] * (256 - across) + b[c] * across + 32768) >> 16) as u8)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde::Deserialize;

    /// The same pictures, parts and whole numbers as the pages' test has (`ui/src/lib/glass/around_cases.py` writes them, with fractions).
    #[derive(Deserialize)]
    struct Cases {
        means: Vec<Means>,
        cuts: Vec<Cut>,
    }

    #[derive(Deserialize)]
    struct Means {
        name: String,
        width: u32,
        height: u32,
        ground: [u8; 3],
        /// Left, top, width, height, and the colour.
        boxes: Vec<[u32; 7]>,
        columns: usize,
        rows: usize,
        /// Column, row, and what the mean is.
        cells: Vec<[usize; 6]>,
    }

    #[derive(Deserialize)]
    struct Cut {
        picture: usize,
        part: [f64; 4],
        size: [usize; 2],
        /// Column, row, and what lies around there.
        at: Vec<[usize; 6]>,
    }

    fn cases() -> Cases {
        serde_json::from_str(include_str!("glass_around_cases.json")).expect("the cases can be read")
    }

    fn picture(case: &Means) -> Image {
        let mut image = Image::new(case.width, case.height);
        for (at, pixel) in image.bgra.chunks_exact_mut(4).enumerate() {
            let (x, y) = (at as u32 % case.width, at as u32 / case.width);
            let on = case.boxes.iter().rev().find(|b| (b[0]..b[0] + b[2]).contains(&x) && (b[1]..b[1] + b[3]).contains(&y));
            let [r, g, b] = on.map_or(case.ground, |b| [b[4] as u8, b[5] as u8, b[6] as u8]);
            pixel.copy_from_slice(&[b, g, r, 255]);
        }
        image
    }

    fn four(at: &[usize; 6]) -> [u8; 4] {
        [at[2] as u8, at[3] as u8, at[4] as u8, at[5] as u8]
    }

    #[test]
    fn the_means_of_the_cases_come_out_byte_for_byte() {
        let cases = cases();
        assert_eq!(cases.means.len(), 4);
        for case in &cases.means {
            let around = Around::of(&picture(case)).expect("a picture with pixels");
            assert_eq!((around.columns, around.rows), (case.columns, case.rows), "{}", case.name);
            for at in &case.cells {
                assert_eq!(around.cells[at[1] * case.columns + at[0]], four(at), "{}: {} {}", case.name, at[0], at[1]);
            }
        }
    }

    #[test]
    fn what_lies_around_the_pixels_of_a_cut_comes_out_byte_for_byte() {
        let cases = cases();
        assert_eq!(cases.cuts.len(), 7);
        for (n, cut) in cases.cuts.iter().enumerate() {
            let around = Around::of(&picture(&cases.means[cut.picture])).unwrap();
            let part = around.part(cut.part[0], cut.part[1], cut.part[2], cut.part[3]);
            let (columns, rows) = part.places(cut.size[0], cut.size[1]);
            assert_eq!((columns.len(), rows.len()), (cut.size[0], cut.size[1]));
            let mut line = Vec::new();
            for at in &cut.at {
                part.row(rows[at[1]], &mut line);
                assert_eq!(Part::at(&line, columns[at[0]]), four(at), "cut {n} at {} {}", at[0], at[1]);
            }
        }
    }

    #[test]
    fn two_cuts_of_one_wallpaper_agree_where_they_meet() {
        // A bar over the whole width, and a panel that begins inside it: the same place of the display has the same colour around it in both.
        let cases = cases();
        let around = Around::of(&picture(&cases.means[0])).unwrap();
        let (width, height) = (960.0, 600.0);
        let of = |x: f64, y: f64, w: f64, h: f64| {
            let part = around.part(x / width, y / height, w / width, h / height);
            let (columns, rows) = part.places(w as usize, h as usize);
            let mut line = Vec::new();
            rows.iter().map(|row| { part.row(*row, &mut line); columns.iter().map(|column| Part::at(&line, *column)).collect::<Vec<_>>() }).collect::<Vec<_>>()
        };
        let (bar, panel) = (of(0.0, 0.0, 960.0, 60.0), of(400.0, 20.0, 300.0, 200.0));
        for y in 20..60 {
            for x in 400..700 {
                let (a, b) = (bar[y][x], panel[y - 20][x - 400]);
                assert!(a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= 1), "{x} {y}: {a:?} and {b:?}");
            }
        }
    }

    #[test]
    fn the_means_are_small_and_a_picture_without_pixels_has_none() {
        assert!(Around::of(&Image::new(0, 5)).is_none());
        for (width, height) in [(1, 1), (3, 700), (960, 600), (600, 960), (3000, 2), (500, 500)] {
            let around = Around::of(&Image::new(width, height)).unwrap();
            assert!(around.bytes() <= 6400, "{width} by {height}: {}", around.bytes());
            assert!(around.columns <= width as usize && around.rows <= height as usize);
            // Far beyond the picture its edge goes on, and nothing panics.
            let (columns, rows) = around.part(-3.0, 5.0, 9.0, 0.0).places(7, 5);
            let mut line = Vec::new();
            for row in rows {
                around.part(0.0, 0.0, 1.0, 1.0).row(row, &mut line);
                assert!(columns.iter().all(|column| Part::at(&line, *column) == [0, 0, 0, 0]));
            }
        }
    }

    /// For whoever changes the means: how long they take, once for each picture. Prints; nothing is asserted.
    #[test]
    #[ignore = "measures"]
    fn the_means_take() {
        for (what, width, height) in [("half of 1920x1200", 960, 600), ("half of 3840x2160", 1920, 1080), ("a softened copy", 480, 300)] {
            let mut image = Image::new(width, height);
            image.bgra.iter_mut().enumerate().for_each(|(at, byte)| *byte = (at * 37 >> 3) as u8);
            let mut best = f64::MAX;
            for _ in 0..20 {
                let started = std::time::Instant::now();
                std::hint::black_box(Around::of(&image));
                best = best.min(started.elapsed().as_secs_f64() * 1000.0);
            }
            println!("{what:20}: {best:7.3} ms for {} pixels", width * height);
        }
    }
}
