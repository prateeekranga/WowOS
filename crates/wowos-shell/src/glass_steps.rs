//! What the glass is made of at each strength, and the limit that keeps text readable on it.
//!
//! Glass is a tint laid over a picture of the wallpaper: `finished = alpha * tint + (1 - alpha) * picture`. The numbers for every kind of
//! glass, scheme, surface and step are in `glass_steps.json`, which the pages read too. A step that lets a lot through (clear, thin, and
//! liquid glass at every step but the densest) cannot keep text readable over every wallpaper by its tint alone, so the picture itself is
//! held: where it would make the finished glass lighter than `hold` (dark glass, light text) or darker (light glass, dark text), it is
//! brought to what the glass may reach. The hue stays.
//!
//! ```text
//! limit = (hold - alpha * grey of the tint) / (1 - alpha) / 255
//! ```
//!
//! The grey of the tint is its red, green and blue added with the weights of WCAG luminance (dark glass) or of luma (light glass), as the
//! numbers are written and not linearised. Dark glass: a pixel whose WCAG luminance, written as sRGB again, is above `limit` is scaled
//! down to it, each channel rounded DOWN. Light glass: a pixel whose luma is below `limit` is mixed with white until its luma is `limit`,
//! each channel rounded UP. So whatever rounding does, the pixel ends on the safe side of the limit. A pixel that is not beyond the limit
//! is not touched at all, which is why today's glass (`frosted` at `standard`, and denser, which has no hold) stays byte for byte what it was.
//!
//! Scaled down alone, a pale sun in an orange glow becomes a flat grey disc. So where the colour around each place is known
//! (`glass_around.rs`), a pixel of dark glass that is above the limit takes its colour from there, the more the brighter it is, and as much
//! of it as what lies around is bright itself: a white star on a black sky stays white. What is bright all over is made a little deeper, because
//! a pale colour that is only dimmed looks like grey. Then the whole is brought to the limit, as before. In numbers, with `have` the grey of
//! the pixel and `lies` the grey around it, both as parts of `limit`:
//!
//! ```text
//! part = min(4 * (have - 1), 1) * min(lies, 1)            mixed = pixel + (around - pixel) * part
//! deep = min(have - 1, max(lies - 1, 0), 2) / 2           rich  = mixed * (1 - deep * (1 - mixed / its largest channel))
//! k    = (limit + .055) / (grey of rich + .055)           held  = (rich + .055) * k - .055, from 0 to 1, rounded DOWN
//! ```
//!
//! `grey of rich` is that of its channels rounded to whole numbers. A pixel that would still be above the limit, by rounding or in very dark
//! channels, is scaled down as above. Light glass, and dark glass whose surroundings are not known, are held as they always were.
//!
//! The pages do the same sums for the stage (`ui/src/lib/glass/limit.ts`), and `glass_limit_cases.json` and `glass_around_cases.json` hold the
//! two to the same whole numbers.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use serde::Deserialize;

use crate::glass_around::Part;
use crate::imaging::Image;
use crate::model::{GlassStep, GridDarkness, Material, Pane, Scheme};

/// The kinds of surface that have a tint of their own: the menu bar, the shelf of the dock, and everything that opens (a panel, a menu,
/// Search, the previews), and the App Grid, which is held by the darkness the person chose and not by a step of the glass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Surface {
    Bar,
    Shelf,
    Panel,
    Grid(GridDarkness),
}

/// What the glass of one pane is made of on one surface.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Make {
    pub scheme: Scheme,
    /// The colour laid over the picture, red, green, blue.
    pub tint: [u8; 3],
    /// How much of the finished glass the tint is, from 0 up to but not including 1.
    pub alpha: f64,
    /// The grey (0 to 255) that the finished glass is held at: at most this for dark glass, at least this for light glass. None where the
    /// glass is not held.
    pub hold: Option<f64>,
}

/// One row of the table: the strength of the tint and the hold.
type Row = (f64, Option<f64>);

/// What the App Grid's overlay is for one darkness: the strength of the tint at the top and at the bottom of it (which the page draws), and the
/// grey that the finished glass is held at, if it is.
#[derive(Clone, Copy, Debug, Deserialize)]
struct GridRow {
    top: f64,
    bottom: f64,
    limit: Option<f64>,
}

#[derive(Deserialize)]
struct Raw {
    tints: BTreeMap<String, BTreeMap<String, [u8; 3]>>,
    steps: BTreeMap<String, BTreeMap<String, BTreeMap<String, BTreeMap<String, Row>>>>,
    grid: BTreeMap<String, GridRow>,
}

/// The table, by kind, scheme, surface and step, as the numbers of the places in these lists.
struct Table {
    tints: [[[u8; 3]; 3]; 2],
    rows: [[[[Option<Row>; 4]; 3]; 2]; 2],
    grid: [Option<GridRow>; 3],
}

const MATERIALS: [(Material, &str); 2] = [(Material::Liquid, "liquid"), (Material::Frosted, "frosted")];
const SCHEMES: [(Scheme, &str); 2] = [(Scheme::Dark, "dark"), (Scheme::Light, "light")];
const DARKNESSES: [(GridDarkness, &str); 3] = [(GridDarkness::Less, "less"), (GridDarkness::Usual, "usual"), (GridDarkness::More, "more")];
const SURFACES: [(Surface, &str); 3] = [(Surface::Bar, "bar"), (Surface::Shelf, "shelf"), (Surface::Panel, "panel")];
/// The steps that have a row. `solid` has none: nothing is cut for it.
const STEPS: [(GlassStep, &str); 4] =
    [(GlassStep::Clear, "clear"), (GlassStep::Thin, "thin"), (GlassStep::Standard, "standard"), (GlassStep::Dense, "dense")];

fn place_of<T: Copy + PartialEq, const N: usize>(list: &[(T, &str); N], one: T) -> Option<usize> {
    list.iter().position(|(item, _)| *item == one)
}

impl Table {
    fn read(text: &str) -> Result<Table, String> {
        let raw: Raw = serde_json::from_str(text).map_err(|error| error.to_string())?;
        let mut table = Table { tints: [[[0; 3]; 3]; 2], rows: [[[[None; 4]; 3]; 2]; 2], grid: [None; 3] };
        for (d, (_, darkness)) in DARKNESSES.iter().enumerate() {
            let row = *raw.grid.get(*darkness).ok_or(format!("no row for the App Grid at {darkness}"))?;
            let fits = |strength: f64| strength.is_finite() && (0.0..1.0).contains(&strength);
            if !(fits(row.top) && fits(row.bottom)) || row.limit.is_some_and(|limit| !limit.is_finite()) {
                return Err(format!("a row that is not one for the App Grid at {darkness}"));
            }
            table.grid[d] = Some(row);
        }
        for (s, (_, scheme)) in SCHEMES.iter().enumerate() {
            for (f, (_, surface)) in SURFACES.iter().enumerate() {
                table.tints[s][f] = *raw.tints.get(*scheme).and_then(|by| by.get(*surface)).ok_or(format!("no tint for {scheme} {surface}"))?;
            }
        }
        for (m, (_, material)) in MATERIALS.iter().enumerate() {
            for (s, (_, scheme)) in SCHEMES.iter().enumerate() {
                for (f, (_, surface)) in SURFACES.iter().enumerate() {
                    for (t, (_, step)) in STEPS.iter().enumerate() {
                        let row = raw.steps.get(*material).and_then(|by| by.get(*scheme)).and_then(|by| by.get(*surface)).and_then(|by| by.get(*step));
                        let row = *row.ok_or(format!("no row for {material} {scheme} {surface} {step}"))?;
                        if !(row.0.is_finite() && (0.0..1.0).contains(&row.0)) || row.1.is_some_and(|hold| !hold.is_finite()) {
                            return Err(format!("a row that is not one for {material} {scheme} {surface} {step}"));
                        }
                        table.rows[m][s][f][t] = Some(row);
                    }
                }
            }
        }
        Ok(table)
    }
}

/// The table that is part of the program, read once. One that cannot be read (a fault of the program, which its tests catch) is an empty
/// one: nothing is then held.
fn table() -> Option<&'static Table> {
    static TABLE: OnceLock<Option<Table>> = OnceLock::new();
    TABLE
        .get_or_init(|| {
            Table::read(include_str!("glass_steps.json")).map_err(|error| log::error!("the table of the glass steps cannot be read: {error}")).ok()
        })
        .as_ref()
}

/// What the glass of `pane` is made of on `surface`. None for a solid pane, which has no picture to lay a tint over.
pub fn make(pane: Pane, surface: Surface) -> Option<Make> {
    let table = table()?;
    let (m, s) = (place_of(&MATERIALS, pane.material)?, place_of(&SCHEMES, pane.scheme)?);
    if let Surface::Grid(darkness) = surface {
        // The tint of everything that opens, laid on at the strength of the top of the overlay, which is the lighter end: what holds there holds
        // at the bottom too. A solid pane has no picture, and nothing to hold.
        if pane.step == GlassStep::Solid {
            return None;
        }
        let row = table.grid[place_of(&DARKNESSES, darkness)?]?;
        let panel = place_of(&SURFACES, Surface::Panel)?;
        return Some(Make { scheme: pane.scheme, tint: table.tints[s][panel], alpha: row.top, hold: row.limit });
    }
    let (f, t) = (place_of(&SURFACES, surface)?, place_of(&STEPS, pane.step)?);
    let (alpha, hold) = table.rows[m][s][f][t]?;
    Some(Make { scheme: pane.scheme, tint: table.tints[s][f], alpha, hold })
}

/// The weights of WCAG relative luminance, and of luma.
const WCAG: [f64; 3] = [0.2126, 0.7152, 0.0722];
const LUMA: [f64; 3] = [0.299, 0.587, 0.114];

/// The linear value of each sRGB number from 0 to 255.
fn linear() -> &'static [f64; 256] {
    static LINEAR: OnceLock<[f64; 256]> = OnceLock::new();
    LINEAR.get_or_init(|| {
        let mut table = [0.0; 256];
        for (c, linear) in table.iter_mut().enumerate() {
            *linear = decode(c as f64 / 255.0);
        }
        table
    })
}

/// A number from 0 to 1 as sRGB gives it, in light.
fn decode(c: f64) -> f64 {
    if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
}

/// Light written as sRGB again, from 0 to 1.
fn encode(y: f64) -> f64 {
    if y <= 0.003_130_8 { y * 12.92 } else { 1.055 * y.powf(1.0 / 2.4) - 0.055 }
}

/// The grey, from 0 to 1, that has the luminance of a colour.
pub(crate) fn grey_of([r, g, b]: [u8; 3]) -> f64 {
    let linear = linear();
    encode(WCAG[0] * linear[usize::from(r)] + WCAG[1] * linear[usize::from(g)] + WCAG[2] * linear[usize::from(b)])
}

/// How many steps `quickly_encode` has a number for.
const QUICK: usize = 1024;

/// What `encode` gives, to within a millionth, without a power: read between numbers that are worked out once, by the square root of the light, over
/// which they lie nearly on a line. The darkest greys, where they do not, are worked out in full.
fn quickly_encode(y: f64) -> f64 {
    static GREYS: OnceLock<[f64; QUICK + 1]> = OnceLock::new();
    if y < 1.0 / 64.0 {
        return encode(y);
    }
    let greys = GREYS.get_or_init(|| std::array::from_fn(|at| encode((at as f64 / QUICK as f64).powi(2))));
    let place = y.sqrt() * QUICK as f64;
    let first = (place as usize).min(QUICK - 1);
    greys[first] + (greys[first + 1] - greys[first]) * (place - first as f64)
}

/// The number that the power of sRGB is taken of is so much larger than the grey, times 1.055.
const TOE: f64 = 0.055;

/// How near to the limit, as a part of the light, a pixel has to be to be worked out in full. A pixel further under it is left as it is without
/// writing its luminance as sRGB, which costs a power; one near it or over it is worked out as the definition says.
const NEAR: f64 = 1e-9;

/// The limit of one make, worked out once for every pixel of a picture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Limit {
    scheme: Scheme,
    /// From 0 to 1, as a grey that is written as sRGB.
    limit: f64,
    /// Dark glass: the light that lies certainly under the limit.
    under: f64,
}

impl Limit {
    /// The limit for this glass, or None where it has none: it is not held, or the glass cannot get beyond its hold.
    pub fn new(make: &Make) -> Option<Limit> {
        let hold = make.hold?;
        let weights = if make.scheme == Scheme::Dark { WCAG } else { LUMA };
        let grey = f64::from(make.tint[0]) * weights[0] + f64::from(make.tint[1]) * weights[1] + f64::from(make.tint[2]) * weights[2];
        let limit = (hold - make.alpha * grey) / (1.0 - make.alpha) / 255.0;
        if !limit.is_finite() {
            return None;
        }
        match make.scheme {
            Scheme::Dark if limit >= 1.0 => None,
            Scheme::Dark => {
                let limit = limit.max(0.0);
                Some(Limit { scheme: Scheme::Dark, limit, under: decode(limit) * (1.0 - NEAR) })
            }
            Scheme::Light if limit <= 0.0 => None,
            Scheme::Light => Some(Limit { scheme: Scheme::Light, limit: limit.min(1.0), under: 0.0 }),
        }
    }

    /// One pixel under the limit of dark glass: None when it is not beyond it.
    fn darker(&self, linear: &[f64; 256], [r, g, b]: [u8; 3]) -> Option<[u8; 3]> {
        let y = WCAG[0] * linear[usize::from(r)] + WCAG[1] * linear[usize::from(g)] + WCAG[2] * linear[usize::from(b)];
        if y <= self.under {
            return None;
        }
        let have = encode(y);
        if have <= self.limit {
            return None;
        }
        let k = self.limit / have;
        Some([(f64::from(r) * k).floor() as u8, (f64::from(g) * k).floor() as u8, (f64::from(b) * k).floor() as u8])
    }

    /// How bright a pixel is that is above the limit of dark glass, as a grey from 0 to 1. None when it is not above it.
    fn above(&self, linear: &[f64; 256], [r, g, b]: [u8; 3]) -> Option<f64> {
        let y = WCAG[0] * linear[usize::from(r)] + WCAG[1] * linear[usize::from(g)] + WCAG[2] * linear[usize::from(b)];
        if y <= self.under {
            return None;
        }
        let have = quickly_encode(y);
        // So near to the limit the full sum decides, as it does in `darker`.
        let have = if have < self.limit + 1e-5 { encode(y) } else { have };
        (have > self.limit).then_some(have)
    }

    /// One pixel of dark glass that is above the limit, `have` bright, with the colour that lies `around` it: red, green, blue, and their grey.
    /// The limit is more than 0.
    fn among(&self, linear: &[f64; 256], rgb: [u8; 3], have: f64, around: [u8; 4]) -> [u8; 3] {
        let over = have / self.limit - 1.0;
        let lies = f64::from(around[3]) / 255.0 / self.limit;
        let part = (4.0 * over).min(1.0) * lies.min(1.0);
        let mixed: [f64; 3] = std::array::from_fn(|c| f64::from(rgb[c]) + (f64::from(around[c]) - f64::from(rgb[c])) * part);
        let top = mixed[0].max(mixed[1]).max(mixed[2]);
        let deep = over.min((lies - 1.0).max(0.0)).min(2.0) / 2.0;
        let rich = mixed.map(|c| c * (1.0 - deep * (1.0 - c / top)));
        let light: f64 = rich.iter().zip(WCAG).map(|(c, weight)| weight * linear[(c + 0.5) as usize]).sum();
        let k = (self.limit + TOE) / (quickly_encode(light) + TOE);
        let held = rich.map(|c| ((c + 255.0 * TOE) * k - 255.0 * TOE).clamp(0.0, 255.0) as u8);
        self.darker(linear, held).unwrap_or(held)
    }

    /// One pixel under the limit of light glass: None when it is not beyond it.
    fn lighter(&self, [r, g, b]: [u8; 3]) -> Option<[u8; 3]> {
        let luma = (LUMA[0] * f64::from(r) + LUMA[1] * f64::from(g) + LUMA[2] * f64::from(b)) / 255.0;
        if luma >= self.limit {
            return None;
        }
        let part = (self.limit - luma) / (1.0 - luma).max(1e-9);
        let up = |c: u8| (f64::from(c) + (255.0 - f64::from(c)) * part - 1e-9).ceil().min(255.0) as u8;
        Some([up(r), up(g), up(b)])
    }

    /// One pixel as the glass holds it: red, green, blue.
    pub fn pixel(&self, rgb: [u8; 3]) -> [u8; 3] {
        let held = match self.scheme {
            Scheme::Dark => self.darker(linear(), rgb),
            Scheme::Light => self.lighter(rgb),
        };
        held.unwrap_or(rgb)
    }

    /// One pixel as the glass holds it where it is known what lies around it.
    pub fn pixel_among(&self, rgb: [u8; 3], around: [u8; 4]) -> [u8; 3] {
        if self.scheme == Scheme::Light || self.limit <= 0.0 {
            return self.pixel(rgb);
        }
        self.above(linear(), rgb).map_or(rgb, |have| self.among(linear(), rgb, have, around))
    }

    /// The whole picture, in place, with the colours around the part of the wallpaper that it shows. What lies around is only looked up where a
    /// pixel is above the limit.
    pub fn apply_among(&self, image: &mut Image, part: &Part) {
        if self.scheme == Scheme::Light || self.limit <= 0.0 {
            return self.apply(image);
        }
        let (width, height) = (image.width as usize, image.height as usize);
        if width == 0 || height == 0 {
            return;
        }
        let linear = linear();
        let (columns, rows) = part.places(width, height);
        let mut line = Vec::new();
        for (pixels, row) in image.bgra.chunks_exact_mut(width * 4).zip(rows) {
            line.clear();
            let mut before: Option<([u8; 3], [u8; 4], [u8; 3])> = None;
            for (pixel, column) in pixels.chunks_exact_mut(4).zip(&columns) {
                let rgb = [pixel[2], pixel[1], pixel[0]];
                let Some(have) = self.above(linear, rgb) else { continue };
                if line.is_empty() {
                    part.row(row, &mut line);
                }
                let around = Part::at(&line, *column);
                let held = match before {
                    Some((seen, there, held)) if seen == rgb && there == around => held,
                    _ => self.among(linear, rgb, have, around),
                };
                before = Some((rgb, around, held));
                (pixel[2], pixel[1], pixel[0]) = (held[0], held[1], held[2]);
            }
        }
    }

    /// The whole picture, in place. The alpha of a pixel is left alone. A pixel that is the same as the one before it, which is most of them in
    /// a picture that was blurred, is not worked out again.
    pub fn apply(&self, image: &mut Image) {
        let linear = linear();
        let mut before: Option<([u8; 3], Option<[u8; 3]>)> = None;
        for pixel in image.bgra.chunks_exact_mut(4) {
            let rgb = [pixel[2], pixel[1], pixel[0]];
            let held = match before {
                Some((seen, held)) if seen == rgb => held,
                _ => {
                    let held = match self.scheme {
                        Scheme::Dark => self.darker(linear, rgb),
                        Scheme::Light => self.lighter(rgb),
                    };
                    before = Some((rgb, held));
                    held
                }
            };
            if let Some([r, g, b]) = held {
                (pixel[2], pixel[1], pixel[0]) = (r, g, b);
            }
        }
    }
}

/// Holds a picture that was cut for this glass under its limit, in place. Does nothing where the glass is not held. `around` is what lies
/// around the part of the wallpaper that the picture shows, where that is known.
pub fn hold_under(image: &mut Image, make: &Make, around: Option<Part>) {
    match (Limit::new(make), around) {
        (Some(limit), Some(part)) => limit.apply_among(image, &part),
        (Some(limit), None) => limit.apply(image),
        (None, _) => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The numbers of the table as the pages have them, and the cases that hold both languages to the same whole numbers.
    const CASES: &str = include_str!("glass_limit_cases.json");

    #[derive(Deserialize)]
    struct Case {
        name: String,
        scheme: Scheme,
        tint: [u8; 3],
        alpha: f64,
        hold: f64,
        #[serde(rename = "in")]
        before: [u8; 3],
        out: [u8; 3],
    }

    fn make_of(case: &Case) -> Make {
        Make { scheme: case.scheme, tint: case.tint, alpha: case.alpha, hold: Some(case.hold) }
    }

    #[test]
    fn the_cases_of_the_glass_library_come_out_byte_for_byte() {
        let cases: Vec<Case> = serde_json::from_str(CASES).expect("the cases can be read");
        assert!(cases.len() >= 100, "the cases are all there: {}", cases.len());
        let mut changed = 0;
        for case in &cases {
            let make = make_of(case);
            let limit = Limit::new(&make);
            let out = limit.map_or(case.before, |limit| limit.pixel(case.before));
            assert_eq!(out, case.out, "{}", case.name);
            changed += usize::from(case.before != case.out);
        }
        assert!(changed >= 40 && changed + 40 <= cases.len(), "the cases are both of pixels that change and of pixels that stay: {changed} of {}", cases.len());
    }

    #[test]
    fn a_whole_picture_is_held_as_each_pixel_of_it_is() {
        let cases: Vec<Case> = serde_json::from_str(CASES).expect("the cases can be read");
        // One picture of the pixels of every case that shares a make, and what the cases say each becomes.
        for case in cases.iter().filter(|case| case.name.contains("liquid dark bar clear: corner")) {
            let make = make_of(case);
            let mut picture = Image::new(3, 1);
            for at in 0..3 {
                picture.bgra[at * 4..at * 4 + 4].copy_from_slice(&[case.before[2], case.before[1], case.before[0], 77]);
            }
            hold_under(&mut picture, &make, None);
            for pixel in picture.bgra.chunks_exact(4) {
                assert_eq!([pixel[2], pixel[1], pixel[0]], case.out, "{}", case.name);
                assert_eq!(pixel[3], 77, "the alpha of a pixel is not touched");
            }
        }
    }

    /// The cases for a pixel whose surroundings are known (`glass_around.rs`), beside the ones above and not in their place.
    #[derive(Deserialize)]
    struct AroundCases {
        pixels: Vec<AroundCase>,
    }

    #[derive(Deserialize)]
    struct AroundCase {
        name: String,
        scheme: Scheme,
        tint: [u8; 3],
        alpha: f64,
        hold: f64,
        #[serde(rename = "in")]
        before: [u8; 3],
        around: [u8; 4],
        out: [u8; 3],
    }

    #[test]
    fn the_cases_with_the_colour_from_around_come_out_byte_for_byte() {
        let cases: AroundCases = serde_json::from_str(include_str!("glass_around_cases.json")).expect("the cases can be read");
        assert!(cases.pixels.len() >= 150, "the cases are all there: {}", cases.pixels.len());
        let mut changed = 0;
        for case in &cases.pixels {
            let make = Make { scheme: case.scheme, tint: case.tint, alpha: case.alpha, hold: Some(case.hold) };
            let out = Limit::new(&make).map_or(case.before, |limit| limit.pixel_among(case.before, case.around));
            assert_eq!(out, case.out, "{}: {:?} among {:?}", case.name, case.before, case.around);
            changed += usize::from(case.before != case.out);
        }
        assert!(changed >= 100 && changed + 20 <= cases.pixels.len(), "pixels that change and pixels that stay: {changed} of {}", cases.pixels.len());
    }

    /// The four bytes that lie around a pixel: a colour and the grey of its luminance.
    fn lying(rgb: [u8; 3]) -> [u8; 4] {
        [rgb[0], rgb[1], rgb[2], (grey_of(rgb) * 255.0).round() as u8]
    }

    #[test]
    fn whatever_lies_around_nothing_goes_over_the_limit_and_what_is_under_it_stays() {
        let mut dice = Dice(0x2545_f491_4f6c_dd1d);
        let mut corners: Vec<[u8; 3]> = (0..8u8).map(|n| [if n & 1 > 0 { 255 } else { 0 }, if n & 2 > 0 { 255 } else { 0 }, if n & 4 > 0 { 255 } else { 0 }]).collect();
        corners.extend((0..=255u8).step_by(15).map(|v| [v, v, v]));
        let rows: Vec<_> = held_rows().into_iter().filter(|(_, make)| make.scheme == Scheme::Dark).collect();
        let (mut touched, mut left, mut brightest) = (0u64, 0u64, 0f64);
        for (name, make) in &rows {
            let Some(limit) = Limit::new(make) else { continue };
            let wanted = the_limit_of(make).unwrap();
            let mut pairs: Vec<([u8; 3], [u8; 3])> = corners.iter().flat_map(|a| corners.iter().map(|b| (*a, *b))).collect();
            pairs.extend((0..300_000 / rows.len()).map(|_| (dice.colour(), dice.colour())));
            for (before, near) in pairs {
                let out = limit.pixel_among(before, lying(near));
                let (have, now) = (reach(make.scheme, before), reach(make.scheme, out));
                assert!(now <= wanted + 1e-6, "{name}: {before:?} among {near:?} became {out:?}, {now} over {wanted}");
                if have <= wanted - 1e-6 {
                    assert_eq!(out, before, "{name}: {before:?} is under the limit and stays, whatever lies around");
                    left += 1;
                } else if have > wanted + 1e-6 {
                    touched += 1;
                    brightest = brightest.max(now / wanted.max(1e-9));
                }
            }
        }
        assert!(touched > 100_000 && left > 20_000, "both sides of the limit were met: {touched} went, {left} stayed");
        assert!(brightest > 0.995, "what is brought down ends at the limit and not far under it: {brightest}");
    }

    #[test]
    fn what_is_held_ends_near_the_limit_so_that_the_glass_does_not_go_dark() {
        // Rounding down takes less than two steps. Only a colour with a channel that is full already ends further down, as a pale blue among a pure
        // violet that is dimmer than the limit: it cannot be made brighter without losing that colour. Then it is about as bright as what lies around.
        let (mut dice, mut full, mut most) = (Dice(31), 0u32, 0f64);
        for (name, make) in held_rows().iter().filter(|(_, make)| make.scheme == Scheme::Dark) {
            let Some(limit) = Limit::new(make) else { continue };
            let wanted = the_limit_of(make).unwrap();
            if wanted < 30.0 {
                continue;
            }
            for _ in 0..4000 {
                let (before, near) = (dice.colour(), dice.colour());
                if reach(make.scheme, before) <= wanted + 0.01 {
                    continue;
                }
                let out = limit.pixel_among(before, lying(near));
                let now = reach(make.scheme, out);
                let least = if out.contains(&255) { wanted.min(reach(make.scheme, near)) - 10.0 } else { wanted - 2.0 };
                assert!(now >= least, "{name}: {before:?} among {near:?} became {out:?}, {now} for {wanted}");
                full += u32::from(out.contains(&255));
                most = most.max(wanted - now);
            }
        }
        assert!(full > 0 && most > 2.0, "colours with a full channel were among them: {full}, the furthest {most} under the limit");
    }

    #[test]
    fn a_white_cloud_stays_neutral_and_a_star_on_a_black_sky_stays_white() {
        let spread = |c: [u8; 3]| c.iter().max().unwrap() - c.iter().min().unwrap();
        for (name, make) in held_rows().iter().filter(|(_, make)| make.scheme == Scheme::Dark) {
            let Some(limit) = Limit::new(make) else { continue };
            for grey in [200u8, 225, 250, 255] {
                assert!(spread(limit.pixel_among([grey; 3], lying([grey; 3]))) <= 1, "{name}: a cloud of {grey}");
                assert!(spread(limit.pixel_among([grey; 3], lying([0; 3]))) <= 1, "{name}: a star of {grey}");
            }
        }
    }

    #[test]
    fn a_pale_sun_takes_the_colour_of_its_glow() {
        // The sun of Ridges at dusk and the glow around it, on the panel of liquid dark glass: the two end as one colour, where scaling down alone
        // leaves a grey disc.
        let make = make(Pane { scheme: Scheme::Dark, material: Material::Liquid, step: GlassStep::Standard }, Surface::Panel).unwrap();
        let limit = Limit::new(&make).unwrap();
        let (sun, glow) = ([255, 226, 196], [240, 145, 95]);
        let apart = |a: [u8; 3], b: [u8; 3]| a.iter().zip(b).map(|(a, b)| a.abs_diff(b)).max().unwrap();
        let (sun_now, glow_now) = (limit.pixel_among(sun, lying(glow)), limit.pixel_among(glow, lying(glow)));
        assert!(apart(sun_now, glow_now) <= 12, "{sun_now:?} in {glow_now:?}");
        assert!(apart(limit.pixel(sun), limit.pixel(glow)) >= 30, "alone the sun would be a disc: {:?} in {:?}", limit.pixel(sun), limit.pixel(glow));
    }

    #[test]
    fn a_picture_is_held_with_its_surroundings_as_each_pixel_of_it_is_and_light_glass_and_a_glass_without_a_hold_know_nothing_of_them() {
        let mut dice = Dice(11);
        let mut wall = Image::new(90, 60);
        for (at, pixel) in wall.bgra.chunks_exact_mut(4).enumerate() {
            let [r, g, b] = dice.colour();
            // Half of it noise, and half of it one colour in long runs, which is worked out once for a run.
            let bgra = if at % 90 < 45 { [b, g, r, 9] } else { [90, 170, 250, 9] };
            pixel.copy_from_slice(&bgra);
        }
        let around = crate::glass_around::Around::of(&wall).unwrap();
        let part = around.part(0.1, 0.2, 0.7, 0.6);
        let mut cut = Image::new(48, 32);
        for (to, from) in cut.bgra.chunks_exact_mut(4).zip(wall.bgra.chunks_exact(4).skip(30)) {
            to.copy_from_slice(from);
        }
        let (columns, rows) = part.places(48, 32);
        for (name, make) in &held_rows() {
            let limit = Limit::new(make).unwrap();
            let mut held = cut.clone();
            hold_under(&mut held, make, Some(part));
            let mut line = Vec::new();
            for (at, (after, before)) in held.bgra.chunks_exact(4).zip(cut.bgra.chunks_exact(4)).enumerate() {
                part.row(rows[at / 48], &mut line);
                let near = Part::at(&line, columns[at % 48]);
                assert_eq!([after[2], after[1], after[0]], limit.pixel_among([before[2], before[1], before[0]], near), "{name} at {at}");
                assert_eq!(after[3], 9, "the alpha of a pixel is not touched");
            }
            let mut alone = cut.clone();
            hold_under(&mut alone, make, None);
            assert_eq!(alone == held, make.scheme == Scheme::Light, "{name}: only dark glass looks around");
        }
        for (material, step) in [(Material::Frosted, GlassStep::Standard), (Material::Frosted, GlassStep::Dense)] {
            let make = make(Pane { scheme: Scheme::Dark, material, step }, Surface::Bar).unwrap();
            let mut same = cut.clone();
            hold_under(&mut same, &make, Some(part));
            assert_eq!(same, cut, "a glass without a hold");
        }
    }

    #[test]
    fn the_quick_grey_is_the_grey_to_within_a_millionth() {
        let mut worst = 0f64;
        for at in 0..=1_000_000 {
            let y = f64::from(at) / 1_000_000.0;
            worst = worst.max((quickly_encode(y) - encode(y)).abs());
        }
        assert!(worst < 1e-6, "{worst}");
        // Rounding can give a light a little over one.
        assert!((quickly_encode(1.0 + 1e-12) - 1.0).abs() < 1e-6);
    }

    /// A small generator of numbers that are the same on every run.
    struct Dice(u64);
    impl Dice {
        fn next(&mut self) -> u64 {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            self.0
        }
        fn colour(&mut self) -> [u8; 3] {
            let n = self.next();
            [n as u8, (n >> 16) as u8, (n >> 32) as u8]
        }
    }

    /// The same definition written the long way, for the check: the limit as a grey from 0 to 255 and how far a colour is above it (dark
    /// glass) or below it (light), both measured apart from the code under test.
    fn reach(scheme: Scheme, [r, g, b]: [u8; 3]) -> f64 {
        let c = |v: u8| f64::from(v) / 255.0;
        match scheme {
            Scheme::Dark => {
                let lin = |v: u8| if c(v) <= 0.04045 { c(v) / 12.92 } else { ((c(v) + 0.055) / 1.055).powf(2.4) };
                let y = 0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b);
                (if y <= 0.003_130_8 { y * 12.92 } else { 1.055 * y.powf(1.0 / 2.4) - 0.055 }) * 255.0
            }
            Scheme::Light => 0.299 * f64::from(r) + 0.587 * f64::from(g) + 0.114 * f64::from(b),
        }
    }

    fn the_limit_of(make: &Make) -> Option<f64> {
        let weights = if make.scheme == Scheme::Dark { WCAG } else { LUMA };
        let grey: f64 = make.tint.iter().zip(weights).map(|(t, w)| f64::from(*t) * w).sum();
        let limit = (make.hold? - make.alpha * grey) / (1.0 - make.alpha);
        match make.scheme {
            Scheme::Dark => (limit < 255.0).then_some(limit.max(0.0)),
            Scheme::Light => (limit > 0.0).then_some(limit.min(255.0)),
        }
    }

    /// Every held row of the table, once for each pane and surface it belongs to.
    fn held_rows() -> Vec<(String, Make)> {
        let mut rows = Vec::new();
        for (material, material_word) in MATERIALS {
            for (scheme, scheme_word) in SCHEMES {
                for (surface, surface_word) in SURFACES {
                    for (step, step_word) in STEPS {
                        let pane = Pane { scheme, material, step };
                        let make = make(pane, surface).expect("every step but solid has a row");
                        if make.hold.is_some() {
                            rows.push((format!("{material_word} {scheme_word} {surface_word} {step_word}"), make));
                        }
                    }
                }
            }
        }
        rows
    }

    /// The pane that the App Grid always has: dark, frosted, standard.
    const GRID_PANE: Pane = Pane { scheme: Scheme::Dark, material: Material::Frosted, step: GlassStep::Standard };

    #[test]
    fn the_app_grid_is_held_by_its_darkness_and_only_when_it_is_less() {
        let less = make(GRID_PANE, Surface::Grid(GridDarkness::Less)).expect("less has a row");
        assert_eq!((less.alpha, less.hold), (0.36, Some(108.0)));
        assert_eq!(less.tint, make(GRID_PANE, Surface::Panel).unwrap().tint, "it is tinted as everything that opens is");
        // The usual and the darker ones are drawn without a limit, as the App Grid always was, whatever the step of the rest.
        for (darkness, alpha) in [(GridDarkness::Usual, 0.6), (GridDarkness::More, 0.78)] {
            let made = make(GRID_PANE, Surface::Grid(darkness)).expect("a row");
            assert_eq!((made.alpha, made.hold), (alpha, None), "{darkness:?}");
            let mut picture = Image::new(2, 1);
            picture.bgra.copy_from_slice(&[255, 255, 255, 255, 0, 0, 0, 255]);
            let before = picture.bgra.clone();
            hold_under(&mut picture, &made, None);
            assert_eq!(picture.bgra, before, "{darkness:?}: nothing is changed in the picture");
        }
        // A solid pane has no picture and nothing to hold.
        assert!(make(Pane { step: GlassStep::Solid, ..GRID_PANE }, Surface::Grid(GridDarkness::Less)).is_none());
    }

    #[test]
    fn a_white_picture_under_the_app_grid_at_less_is_held_so_that_names_stay_readable() {
        let make = make(GRID_PANE, Surface::Grid(GridDarkness::Less)).unwrap();
        let limit = the_limit_of(&make).expect("less has a limit");
        let mut picture = Image::new(1, 1);
        picture.bgra.copy_from_slice(&[255, 255, 255, 255]);
        hold_under(&mut picture, &make, None);
        let held = [picture.bgra[2], picture.bgra[1], picture.bgra[0]];
        assert!(reach(Scheme::Dark, held) <= limit + 1.0, "{held:?} reaches {} over {limit}", reach(Scheme::Dark, held));
        assert!(held != [255, 255, 255], "white is brought down");
        // A picture that is dark already is left as it is.
        let mut dark = Image::new(1, 1);
        dark.bgra.copy_from_slice(&[20, 20, 20, 255]);
        hold_under(&mut dark, &make, None);
        assert_eq!(dark.bgra, [20, 20, 20, 255]);
    }

    #[test]
    fn the_table_is_whole_and_todays_glass_is_never_held() {
        let table = Table::read(include_str!("glass_steps.json")).expect("the table can be read");
        assert!(table.rows.iter().flatten().flatten().flatten().all(Option::is_some));
        for surface in [Surface::Bar, Surface::Shelf, Surface::Panel] {
            for scheme in [Scheme::Dark, Scheme::Light] {
                for step in [GlassStep::Standard, GlassStep::Dense] {
                    let pane = Pane { scheme, material: Material::Frosted, step };
                    assert_eq!(make(pane, surface).and_then(|make| make.hold), None, "frosted {step:?} is today's glass and is not held");
                }
                assert_eq!(make(Pane { scheme, material: Material::Liquid, step: GlassStep::Solid }, surface), None, "solid has no glass");
            }
        }
        // The panel of dark glass at standard, frosted, is today's: a tint of 34, 37, 45 at .84.
        let today = make(Pane { scheme: Scheme::Dark, material: Material::Frosted, step: GlassStep::Standard }, Surface::Panel).unwrap();
        assert_eq!((today.tint, today.alpha), ([34, 37, 45], 0.84));
        // The held rows that there are, so that one that goes missing is noticed: the 24 of liquid glass, and the clear and thin steps of
        // frosted glass (the shelf has only clear), which are 10.
        assert_eq!(held_rows().len(), 34);
    }

    #[test]
    fn a_table_that_cannot_be_read_says_so_and_a_row_that_is_not_one_is_refused() {
        assert!(Table::read("").is_err());
        assert!(Table::read("{}").is_err());
        let text = include_str!("glass_steps.json");
        assert!(Table::read(&text.replace("[0.2, 104]", "[1.2, 104]")).is_err(), "a tint that is the whole glass or more");
        assert!(Table::read(&text.replace("\"liquid\"", "\"runny\"")).is_err(), "a kind that is not there");
    }

    #[test]
    fn nothing_goes_over_the_limit_and_what_is_under_it_stays_as_it_is() {
        let mut dice = Dice(0x9e37_79b9_7f4a_7c15);
        let mut colours: Vec<[u8; 3]> = (0..8u8).map(|n| [if n & 1 > 0 { 255 } else { 0 }, if n & 2 > 0 { 255 } else { 0 }, if n & 4 > 0 { 255 } else { 0 }]).collect();
        colours.extend((0..=255u8).map(|v| [v, v, v]));
        let rows = held_rows();
        let randoms = 400_000 / rows.len();
        let (mut touched, mut left, mut total) = (0u64, 0u64, 0u64);
        for (name, make) in &rows {
            let Some(limit) = Limit::new(make) else { continue };
            let wanted = the_limit_of(make).expect("a limit that the code has is one that the check has");
            let mut all = colours.clone();
            all.extend((0..randoms).map(|_| dice.colour()));
            for before in all {
                let out = limit.pixel(before);
                let (have, now) = (reach(make.scheme, before), reach(make.scheme, out));
                total += 1;
                match make.scheme {
                    Scheme::Dark => {
                        assert!(now <= wanted + 1e-6, "{name}: {before:?} became {out:?}, {now} over {wanted}");
                        assert!(out.iter().zip(before).all(|(o, b)| *o <= b), "{name}: dark glass only ever takes light away");
                        if have <= wanted - 1e-6 {
                            assert_eq!(out, before, "{name}: {before:?} is under the limit and stays");
                            left += 1;
                        } else if have > wanted + 1e-6 {
                            assert_ne!(out, before, "{name}: {before:?} is over the limit and goes");
                            touched += 1;
                        }
                    }
                    Scheme::Light => {
                        assert!(now >= wanted - 1e-6, "{name}: {before:?} became {out:?}, {now} under {wanted}");
                        assert!(out.iter().zip(before).all(|(o, b)| *o >= b), "{name}: light glass only ever takes darkness away");
                        if have >= wanted + 1e-6 {
                            assert_eq!(out, before, "{name}: {before:?} is above the limit and stays");
                            left += 1;
                        } else if have < wanted - 1e-6 {
                            assert_ne!(out, before, "{name}: {before:?} is under the limit and goes");
                            touched += 1;
                        }
                    }
                }
            }
        }
        assert!(total > 300_000, "a few hundred thousand colours were looked at: {total}");
        assert!(touched > 50_000 && left > 50_000, "both sides of the limit were met: {touched} went, {left} stayed");
    }

    #[test]
    fn a_picture_that_is_held_is_held_pixel_by_pixel_and_one_that_is_not_is_left_alone() {
        let mut dice = Dice(7);
        let mut picture = Image::new(64, 48);
        for pixel in picture.bgra.chunks_exact_mut(4) {
            let [r, g, b] = dice.colour();
            pixel.copy_from_slice(&[b, g, r, 255]);
        }
        for (name, make) in &held_rows() {
            let mut held = picture.clone();
            hold_under(&mut held, make, None);
            let limit = Limit::new(make).expect("a held row has a limit");
            for (after, before) in held.bgra.chunks_exact(4).zip(picture.bgra.chunks_exact(4)) {
                assert_eq!([after[2], after[1], after[0]], limit.pixel([before[2], before[1], before[0]]), "{name}");
            }
        }
        // Today's glass has no hold: not a byte changes.
        let today = make(Pane { scheme: Scheme::Dark, material: Material::Frosted, step: GlassStep::Standard }, Surface::Bar).unwrap();
        let mut same = picture.clone();
        hold_under(&mut same, &today, None);
        assert_eq!(same, picture);
    }

    #[test]
    fn a_glass_that_cannot_get_beyond_its_hold_has_no_limit() {
        let dark = |alpha, hold| Make { scheme: Scheme::Dark, tint: [24, 27, 34], alpha, hold: Some(hold) };
        let light = |alpha, hold| Make { scheme: Scheme::Light, tint: [250, 251, 253], alpha, hold: Some(hold) };
        assert_eq!(Limit::new(&dark(0.25, 255.0)), None, "the hold is above all that the tint and the picture can reach");
        assert_eq!(Limit::new(&light(0.3, 5.0)), None, "the hold is under the tint's own grey");
        assert_eq!(Limit::new(&Make { hold: None, ..dark(0.3, 0.0) }), None);
        // The tint alone is brighter than the hold: the limit is zero and every pixel that is not black goes black.
        let black = Limit::new(&dark(0.2, 5.0)).expect("there is a limit");
        assert_eq!((black.pixel([255, 255, 255]), black.pixel([1, 0, 0]), black.pixel([0, 0, 0])), ([0; 3], [0; 3], [0; 3]));
        // Nothing here is a number that is not a number.
        assert_eq!(Limit::new(&dark(f64::NAN, 100.0)), None);
        assert_eq!(Limit::new(&dark(1.0, 100.0)), None);
    }

    #[test]
    fn white_on_dark_glass_and_black_on_light_glass_keep_their_contrast_on_everything_the_wallpaper_can_be() {
        // What the pages lay over the glass: the text colours of the tokens (`ui/src/app.css`). The weakest pair of the bar and
        // of the panel (the dock's shelf has no text) over the corners of the colour cube, all greys and a good many random colours, with
        // the finished glass in whole pixel values as it is on the screen.
        let ink = |scheme, material| match (material, scheme) {
            (Material::Frosted, Scheme::Dark) => (0.94, 0.72),
            (Material::Frosted, Scheme::Light) => (0.88, 0.62),
            (Material::Liquid, Scheme::Dark) => (0.94, 0.80),
            (Material::Liquid, Scheme::Light) => (0.88, 0.64),
        };
        let ratio = |a: [f64; 3], b: [f64; 3]| {
            let lum = |c: [f64; 3]| 0.2126 * decode(c[0]) + 0.7152 * decode(c[1]) + 0.0722 * decode(c[2]);
            let (a, b) = (lum(a), lum(b));
            (a.max(b) + 0.05) / (a.min(b) + 0.05)
        };
        let whole = |c: f64| (c.clamp(0.0, 1.0) * 255.0).round() / 255.0;
        let mut dice = Dice(99);
        let mut weakest = f64::MAX;
        for material in [Material::Liquid, Material::Frosted] {
            for scheme in [Scheme::Dark, Scheme::Light] {
                for surface in [Surface::Bar, Surface::Panel] {
                    for (step, step_word) in STEPS {
                        let make = make(Pane { scheme, material, step }, surface).unwrap();
                        let limit = Limit::new(&make);
                        let (fg, dim) = ink(scheme, material);
                        let mut colours: Vec<[u8; 3]> = (0..8u8).map(|n| [if n & 1 > 0 { 255 } else { 0 }, if n & 2 > 0 { 255 } else { 0 }, if n & 4 > 0 { 255 } else { 0 }]).collect();
                        colours.extend((0..=255u8).map(|v| [v, v, v]));
                        colours.extend((0..6000).map(|_| dice.colour()));
                        for before in colours {
                            let held = limit.map_or(before, |limit| limit.pixel(before));
                            let glass = [0, 1, 2].map(|c| whole(f64::from(make.tint[c]) / 255.0 * make.alpha + f64::from(held[c]) / 255.0 * (1.0 - make.alpha)));
                            let text = if scheme == Scheme::Dark { 1.0 } else { 0.0 };
                            for (what, strength) in [("text", fg), ("dim text", dim)] {
                                if what == "dim text" && surface != Surface::Panel {
                                    continue;
                                }
                                let top = glass.map(|g| whole(text * strength + g * (1.0 - strength)));
                                let r = ratio(top, glass);
                                weakest = weakest.min(r);
                                assert!(r >= 4.5, "{material:?} {scheme:?} {surface:?} {step_word}: {what} over {before:?} has {r:.2}:1");
                            }
                        }
                    }
                }
            }
        }
        assert!(weakest < 6.0, "the check looks at pairs that are close to the edge: {weakest}");
    }

    /// For whoever changes the limit: how long it takes on a picture of the size of a menu, a panel and a dock window, for a picture that is
    /// nearly all under the limit, one that is nearly all over it and one of noise. Prints; nothing is asserted. In a build with optimisation:
    /// `cargo test -p wowos-shell --release -- --ignored --nocapture the_limit_takes`
    #[test]
    #[ignore = "measures"]
    fn the_limit_takes() {
        let mut dice = Dice(5);
        let mut smooth = |width: u32, height: u32, over: bool| {
            let mut picture = Image::new(width, height);
            for (at, pixel) in picture.bgra.chunks_exact_mut(4).enumerate() {
                let (x, y) = ((at as u32 % width) as f64 / f64::from(width), (at as u32 / width) as f64 / f64::from(height));
                let base = if over { 150.0 + 90.0 * x } else { 10.0 + 70.0 * y };
                let grain = (dice.next() % 4) as f64;
                pixel.copy_from_slice(&[(base + grain + 10.0 * y) as u8, (base + grain) as u8, (base + grain * 2.0 - 8.0 * x) as u8, 255]);
            }
            picture
        };
        let make = make(Pane { scheme: Scheme::Dark, material: Material::Liquid, step: GlassStep::Clear }, Surface::Panel).unwrap();
        let light = make_of_light();
        for (what, width, height) in [("menu 240x300", 120, 150), ("panel 500x750", 250, 375), ("dock window 1920x300", 960, 150), ("display half 1920x1200", 1920, 1200)] {
            for (kind, picture) in [("under", smooth(width, height, false)), ("over", smooth(width, height, true))] {
                let around = crate::glass_around::Around::of(&picture).unwrap();
                let whole = around.part(0.0, 0.0, 1.0, 1.0);
                for (scheme, make, near) in [("dark, alone", &make, None), ("dark", &make, Some(whole)), ("light", &light, None)] {
                    let mut best = f64::MAX;
                    for _ in 0..20 {
                        let mut copy = picture.clone();
                        let started = std::time::Instant::now();
                        hold_under(&mut copy, make, near);
                        best = best.min(started.elapsed().as_secs_f64() * 1000.0);
                    }
                    println!("{what:24} {kind:5} {scheme:11}: {best:7.3} ms for {} pixels", width * height);
                }
            }
        }
    }

    fn make_of_light() -> Make {
        make(Pane { scheme: Scheme::Light, material: Material::Liquid, step: GlassStep::Clear }, Surface::Panel).unwrap()
    }
}
