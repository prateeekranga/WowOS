//! The pictures of apps on tiles of one shape and size.
//!
//! On Windows every program draws its icon as it likes: a circle, a folder, a cone, a bare letter. Side by side in the dock they look
//! ragged. Here each picture is put on a tile that is the same for all: WowOS's rounded square (`CORNER`), `FILL` of the picture wide.
//!
//! - A picture that is a tile already (opaque to near its edges, nearly square) fills the whole tile and is cut to our shape.
//! - Any other lies on a quiet "paper" tile, or on "ink" when it would not be seen on paper (its outline is nearly white).
//!
//! Everything is made at the size of the source, in a canvas that the drawing is not scaled to, and scaled once at the end, so that
//! the edges are smooth. A picture that is too small for that is made larger first, so that our own rim is never blown up.
//! The pixels are premultiplied, as the shell gives them.

use windows::Win32::Foundation::E_FAIL;
use windows::core::{Error, Result};

use crate::icons::{CORNER, FILL, scale_square};
use crate::imaging::{Image, enlarged};

/// Left, top, right and bottom of a part of a picture, the far edges not included.
type Rect = (u32, u32, u32, u32);

/// The share of the tile's side that a drawing takes by its longer side, when it covers about as much of its box as a square does.
const REACH: f64 = 0.74;
/// The most a drawing may take, however little of its box it covers.
const MOST_REACH: f64 = 0.86;
/// What a drawing that "fills its box" covers of it, and how fast a drawing that covers less is allowed to grow.
const FULL: f64 = 0.8;
const EASE: f64 = 0.35;

/// Pixels at least this opaque are the drawing's body: a soft shadow round it is not.
const BODY_ALPHA: u8 = 128;
/// What can be seen at all.
const SEEN_ALPHA: u8 = 13;
/// Pixels at least this opaque make a tile's solid part.
const SOLID_ALPHA: u8 = 200;
/// Pixels this opaque are a tile's own colour, to the edge.
const OPAQUE_ALPHA: u8 = 240;
/// The sides of a tile that is one already may differ by this share of the longer one.
const SIDES_DIFFER: u32 = 20;
/// An edge of a tile is opaque over at least this share (in tenths) of its length, a little inside it.
const EDGE_OPAQUE: usize = 4;
/// A picture is a tile only if it fills at least this share (in percent) of our shape, once it is set on it. A bag with a handle and four
/// petals have something at each side, and have holes.
const COVERS: u32 = 98;
/// A tile picture at most this many pixels wide was made small and is blown up, with whatever is at its edge: a border of one colour, which
/// then is a wide fuzzy band along our rim.
const SMALL: u32 = 96;
/// A step of colour (the three channels added) that is more than this ends a border.
const STEP: i32 = 60;
/// A drawing whose outline is at least this light (0 to 1), over at least this share (in tenths) of its length, is not seen on paper.
const LIGHT: f32 = 0.8;
const MOSTLY: u32 = 6;

/// The hairline along the inside of the rim, as a share of the tile's side.
const RIM: f64 = 0.012;
/// How far in from the rim, as a share of the tile's side, a picture that is a tile is looked at for what it leaves out. A tile that is
/// still taken for one has corners with a radius of up to about 42 % of its side, and leaves that far (0.08 of it) empty where ours is full.
const REPAIR: f32 = 0.08;

/// What a picture lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ground {
    Paper,
    Ink,
}

impl Ground {
    /// Colour at the top and at the bottom of the tile.
    fn ends(self) -> ([f32; 3], [f32; 3]) {
        match self {
            Ground::Paper => ([255.0, 255.0, 255.0], [230.0, 233.0, 239.0]),
            Ground::Ink => ([75.0, 80.0, 91.0], [38.0, 42.0, 50.0]),
        }
    }
}

/// What is to be made of a picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Plan {
    /// The picture is a tile already: this part of it fills ours.
    Fill(Rect),
    /// Any other: this part of it, the drawing, lies on a tile of this ground.
    Lay(Rect, Ground),
}

fn alpha_at(image: &Image, x: u32, y: u32) -> u8 {
    image.bgra[((y * image.width + x) * 4 + 3) as usize]
}

/// The smallest rectangle inside `within` that holds every pixel more opaque than `over`. Looks in from each side and stops at the first
/// line that has one, which is quick for a picture with room round it.
pub(crate) fn bounds_over(image: &Image, over: u8, within: Rect) -> Option<Rect> {
    let (left, top, right, bottom) = within;
    let row_has = |y: u32| (left..right).any(|x| alpha_at(image, x, y) > over);
    let top = (top..bottom).find(|y| row_has(*y))?;
    let bottom = (top..bottom).rev().find(|y| row_has(*y))? + 1;
    let column_has = |x: u32| (top..bottom).any(|y| alpha_at(image, x, y) > over);
    let left = (left..right).find(|x| column_has(*x))?;
    let right = (left..right).rev().find(|x| column_has(*x))? + 1;
    Some((left, top, right, bottom))
}

/// Where the drawing is: what is mostly there, so that a soft shadow does not make it larger; else whatever can be seen at all.
fn body_of(image: &Image) -> Option<Rect> {
    let all = (0, 0, image.width, image.height);
    bounds_over(image, BODY_ALPHA - 1, all).or_else(|| bounds_over(image, SEEN_ALPHA - 1, all))
}

/// Every `STRIDE`th pixel of a part of a picture, which is as much as is needed to say how full it is.
const STRIDE: usize = 3;

fn sampled(part: Rect) -> impl Iterator<Item = (u32, u32)> {
    let (left, top, right, bottom) = part;
    (top..bottom).step_by(STRIDE).flat_map(move |y| (left..right).step_by(STRIDE).map(move |x| (x, y)))
}

/// Whether the solid part is a tile: nearly square, opaque along the middle of each side a little inside it (which a square and a
/// rounded square of any radius are, and a circle is not), and filling our shape.
fn is_tile(image: &Image, solid: Rect) -> bool {
    let (left, top, right, bottom) = solid;
    let (width, height) = (right - left, bottom - top);
    if width.min(height) < 16 || width.abs_diff(height) * SIDES_DIFFER > width.max(height) {
        return false;
    }
    let depth = (width.min(height) / 50).max(2);
    let opaque = |x: u32, y: u32| alpha_at(image, x, y) >= OPAQUE_ALPHA;
    let sides = [
        (left..right).filter(|x| opaque(*x, top + depth)).count(),
        (left..right).filter(|x| opaque(*x, bottom - 1 - depth)).count(),
        (top..bottom).filter(|y| opaque(left + depth, *y)).count(),
        (top..bottom).filter(|y| opaque(right - 1 - depth, *y)).count(),
    ];
    let long = [width, width, height, height];
    if sides.iter().zip(long).any(|(open, long)| open * 10 < long as usize * EDGE_OPAQUE) {
        return false;
    }
    filled(image, solid) * 100.0 >= f64::from(COVERS)
}

/// The distance from our rim that is made up from what is next to it, where a picture that is a tile leaves something out (the corners of
/// a tile rounder than ours, and its own soft edge), as a share of the tile's side.
fn repair_zone(shape: &Shape, rim: &Rim) -> f32 {
    (shape.half * 2.0 * REPAIR).max(2.0 * rim.width + 1.0)
}

/// How much of our shape the part `solid` of the picture fills, 0 to 1, as it is set on our tile. What is nearer to the rim than
/// `repair_zone` does not count, since that is made up.
fn filled(image: &Image, solid: Rect) -> f64 {
    let (left, top, right, bottom) = solid;
    let side = (f64::from((right - left).min(bottom - top)) / FILL).round().max(1.0) as u32;
    let (shape, rim) = (Shape::of(side), Rim::of(side, None));
    let (dx, dy) = offset(solid, side);
    let zone = repair_zone(&shape, &rim);
    let (mut inside, mut full) = (0u32, 0u32);
    for y in (0..side).step_by(STRIDE) {
        let (first, end) = shape.flat(y, zone);
        let sy = i64::from(y) + dy;
        for x in (first..end).step_by(STRIDE) {
            let sx = i64::from(x) + dx;
            inside += 1;
            let there = (0..i64::from(image.width)).contains(&sx) && (0..i64::from(image.height)).contains(&sy);
            full += u32::from(there && alpha_at(image, sx as u32, sy as u32) >= SOLID_ALPHA);
        }
    }
    f64::from(full) / f64::from(inside.max(1))
}

/// How much of its box the drawing covers, 0 to 1, with its transparency counted.
fn covered(image: &Image, body: Rect) -> f64 {
    let (sum, all) = sampled(body).fold((0u64, 0u64), |(sum, all), (x, y)| (sum + u64::from(alpha_at(image, x, y)), all + 1));
    sum as f64 / (255.0 * all as f64)
}

/// How much of the tile's side a drawing takes by its longer side: more for one that covers little of its box (a circle, a ring, a thin
/// letter), which looks smaller than a square drawn as far out, and never more than `MOST_REACH`.
fn reach(covered: f64) -> f64 {
    (REACH * (FULL / covered.max(0.05)).powf(EASE)).clamp(REACH, MOST_REACH)
}

/// Whether the drawing would not be seen on paper: the pixels along its own edge are nearly white. The edge is that of what is solid. Only a
/// drawing that is see-through all over has none, and is judged by where it begins to be one.
fn needs_ink(image: &Image, body: Rect) -> bool {
    [SOLID_ALPHA, BODY_ALPHA, SEEN_ALPHA].into_iter().find_map(|alpha| light_edge(image, body, alpha)).unwrap_or(false)
}

/// Whether most of the pixels where a line across the drawing from each side first meets this alpha or more are nearly white. What is round
/// them is not measured, nor is what is inside. `None` when no line meets any.
fn light_edge(image: &Image, body: Rect, alpha: u8) -> Option<bool> {
    let (left, top, right, bottom) = body;
    let (mut met, mut light) = (0u32, 0u32);
    let mut solid = |x: u32, y: u32| {
        let at = ((y * image.width + x) * 4) as usize;
        let p = &image.bgra[at..at + 4];
        if p[3] < alpha {
            return false;
        }
        met += 1;
        // Back to the colour that was drawn: the pixel holds it multiplied by its alpha.
        let straight = |c: u8| (f32::from(c) * 255.0 / f32::from(p[3])).min(255.0);
        if (0.0722 * straight(p[0]) + 0.7152 * straight(p[1]) + 0.2126 * straight(p[2])) / 255.0 >= LIGHT {
            light += 1;
        }
        true
    };
    let lines = |from: u32, to: u32| (from..to).step_by(((to - from) / 48).max(1) as usize);
    for y in lines(top, bottom) {
        let _ = (left..right).find(|x| solid(*x, y));
        let _ = (left..right).rev().find(|x| solid(*x, y));
    }
    for x in lines(left, right) {
        let _ = (top..bottom).find(|y| solid(x, *y));
        let _ = (top..bottom).rev().find(|y| solid(x, *y));
    }
    (met > 0).then(|| light * 10 >= met * MOSTLY)
}

/// What is to be done with a picture, or `None` when nothing of it can be seen.
pub(crate) fn plan(image: &Image) -> Option<Plan> {
    let body = body_of(image)?;
    if let Some(solid) = bounds_over(image, SOLID_ALPHA - 1, body)
        && is_tile(image, solid)
    {
        return Some(Plan::Fill(solid));
    }
    Some(Plan::Lay(body, if needs_ink(image, body) { Ground::Ink } else { Ground::Paper }))
}

/// Our tile in a canvas: where it is and how far a point lies from its rim.
struct Shape {
    centre: f32,
    half: f32,
    radius: f32,
}

impl Shape {
    /// A tile of `FILL` of a canvas `side` wide, in the middle of it.
    fn of(side: u32) -> Shape {
        let tile = side as f32 * FILL as f32;
        Shape { centre: side as f32 / 2.0, half: tile / 2.0, radius: tile * CORNER as f32 }
    }

    /// How far the middle of pixel (`x`, `y`) is outside the rim: negative inside it.
    fn distance(&self, x: u32, y: u32) -> f32 {
        let inner = self.half - self.radius;
        let qx = (x as f32 + 0.5 - self.centre).abs() - inner;
        let qy = (y as f32 + 0.5 - self.centre).abs() - inner;
        if qx > 0.0 && qy > 0.0 { qx.hypot(qy) - self.radius } else { qx.max(qy) - self.radius }
    }

    /// The pixels of row `y` from `first` up to `end` that are whole inside the tile and at least `zone` from its rim, so that they need nothing
    /// worked out one by one. Empty (`first` not below `end`) for a row that has none. A pixel is kept in at each end for the rounding.
    fn flat(&self, y: u32, zone: f32) -> (u32, u32) {
        let dy = (y as f32 + 0.5 - self.centre).abs();
        let inner = self.half - self.radius;
        let reach = if dy <= inner {
            self.half - zone
        } else {
            let (left, down) = (self.radius - zone, dy - inner);
            if down >= left {
                return (0, 0);
            }
            inner + (left * left - down * down).sqrt()
        };
        if reach < 1.0 {
            return (0, 0);
        }
        ((self.centre - reach - 0.5).ceil().max(0.0) as u32 + 1, (self.centre + reach - 0.5).floor().max(0.0) as u32)
    }

    /// The pixels of row `y` that are not `flat` and may hold some of the tile: before and after the flat ones, or all there could be.
    fn round(&self, y: u32, zone: f32, side: u32) -> impl Iterator<Item = u32> + use<> {
        let (first, end) = self.flat(y, zone);
        let (from, to) = ((self.centre - self.half).floor().max(0.0) as u32, ((self.centre + self.half).ceil() as u32).min(side));
        let (before, after) = if first < end { (from..first.max(from), end.min(to)..to) } else { (from..to, 0..0) };
        before.chain(after)
    }

    /// Where a row is between the top (0) and the bottom (1) of the tile.
    fn down(&self, y: u32) -> f32 {
        ((y as f32 + 0.5 - (self.centre - self.half)) / (2.0 * self.half)).clamp(0.0, 1.0)
    }
}

/// How much of the pixel that lies `depth` inside the rim is in the strip from `from` to `to` inside it.
fn strip(depth: f32, from: f32, to: f32) -> f32 {
    (depth - from + 0.5).clamp(0.0, 1.0) * (to - depth + 0.5).clamp(0.0, 1.0)
}

fn mix(under: f32, over: f32, amount: f32) -> f32 {
    under + (over - under) * amount
}

/// The hairlines along the rim. Light, brighter at the top, just inside it (`ink` and a picture that fills the tile) or inside a
/// hairline of shade (paper), so that a paper tile is still seen on white glass and an ink tile on dark glass.
struct Rim {
    width: f32,
    shaded: bool,
}

impl Rim {
    fn of(side: u32, ground: Option<Ground>) -> Rim {
        Rim { width: ((side as f64 * FILL * RIM) as f32).max(1.0), shaded: ground == Some(Ground::Paper) }
    }

    /// The colour of a point `depth` inside the rim and `down` the tile, whose own colour is `under`.
    fn over(&self, under: [f32; 3], depth: f32, down: f32) -> [f32; 3] {
        let width = self.width;
        let light = strip(depth, if self.shaded { width } else { 0.0 }, if self.shaded { 2.0 * width } else { width }) * mix(0.9, 0.25, down);
        let shade = if self.shaded { strip(depth, 0.0, width) * 0.16 } else { 0.0 };
        under.map(|c| mix(mix(c, 255.0, light), 29.0, shade))
    }
}

fn premultiplied(rgb: [f32; 3], cover: f32) -> [u8; 4] {
    let [r, g, b] = rgb.map(|c| (c * cover + 0.5) as u8);
    [b, g, r, (cover * 255.0 + 0.5) as u8]
}

/// How far the middle of `part` of a picture is from the middle of a canvas `side` wide, in pixels: a pixel of the canvas is the pixel of
/// the picture that far away.
fn offset(part: Rect, side: u32) -> (i64, i64) {
    let from = |near: u32, far: u32| (f64::from(near + far) / 2.0 - f64::from(side) / 2.0).round() as i64;
    (from(part.0, part.2), from(part.1, part.3))
}

/// How wide the canvas is of a tile that the part `solid` of a picture fills.
fn side_filled_by(solid: Rect) -> u32 {
    let (left, top, right, bottom) = solid;
    (f64::from((right - left).min(bottom - top)) / FILL).round().max(1.0) as u32
}

/// How wide the canvas is of a tile that the drawing `body` lies on.
fn side_under(image: &Image, body: Rect) -> u32 {
    let (left, top, right, bottom) = body;
    let longer = f64::from((right - left).max(bottom - top));
    (longer / reach(covered(image, body)) / FILL).round().max(1.0) as u32
}

/// Sets every pixel of `row` (whole pixels, four bytes each) to `pixel`, by doubling what is there.
fn run(row: &mut [u8], pixel: [u8; 4]) {
    let Some(first) = row.get_mut(..4) else { return };
    first.copy_from_slice(&pixel);
    let mut done = 4;
    while done < row.len() {
        let more = done.min(row.len() - done);
        row.copy_within(..more, done);
        done += more;
    }
}

/// How many pixels in from the edge of the part `solid` of a picture its own border goes: the pixels, along the middle of a side, before the
/// colour steps by more than `STEP`. The least of the four sides, so that a picture with something like it at only some of them is left alone.
fn border_of(image: &Image, solid: Rect) -> u32 {
    let (left, top, right, bottom) = solid;
    let limit = ((right - left).min(bottom - top) / 10).max(3);
    let straight = |(x, y): (u32, u32)| {
        let at = ((y * image.width + x) * 4) as usize;
        let p = &image.bgra[at..at + 4];
        [p[0], p[1], p[2]].map(|c| i32::from(c) * 255 / i32::from(p[3].max(1)))
    };
    // `at(line, depth)` is the pixel `depth` in from the edge, on the line that is `line` along it.
    let along = |at: &dyn Fn(u32, u32) -> (u32, u32), from: u32, to: u32| {
        let mut widths = [1, 2, 3, 4, 5].map(|n| {
            let line = from + (to - from) * n / 6;
            let step = |depth: u32| straight(at(line, depth)).iter().zip(straight(at(line, depth - 1))).map(|(a, b)| (a - b).abs()).sum::<i32>();
            (1..=limit).find(|depth| step(*depth) > STEP).unwrap_or(0)
        });
        widths.sort_unstable();
        widths[2]
    };
    [
        along(&|line, depth| (left + depth, line), top, bottom),
        along(&|line, depth| (right - 1 - depth, line), top, bottom),
        along(&|line, depth| (line, top + depth), left, right),
        along(&|line, depth| (line, bottom - 1 - depth), left, right),
    ]
    .into_iter()
    .min()
    .unwrap_or(0)
}

/// The colour of the edge of the part `solid` of a picture, red, green and blue: the mean of its pixels that are whole, along the four sides.
fn edge_colour(image: &Image, solid: Rect) -> [f32; 3] {
    let (left, top, right, bottom) = solid;
    let (mut sum, mut count) = ([0.0f32; 3], 0.0f32);
    let mut take = |x: u32, y: u32| {
        let at = ((y * image.width + x) * 4) as usize;
        let p = &image.bgra[at..at + 4];
        if p[3] >= OPAQUE_ALPHA {
            for (sum, c) in sum.iter_mut().zip([p[2], p[1], p[0]]) {
                *sum += f32::from(c) * 255.0 / f32::from(p[3]);
            }
            count += 1.0;
        }
    };
    for x in (left..right).step_by(STRIDE) {
        take(x, top);
        take(x, bottom - 1);
    }
    for y in (top..bottom).step_by(STRIDE) {
        take(left, y);
        take(right - 1, y);
    }
    if count == 0.0 { Ground::Paper.ends().0 } else { sum.map(|c| c / count) }
}

/// `part` without a strip `by` pixels wide at each side.
fn inset(part: Rect, by: u32) -> Rect {
    let (left, top, right, bottom) = part;
    if (right - left).min(bottom - top) <= 2 * by { part } else { (left + by, top + by, right - by, bottom - by) }
}

/// What of a picture that is a tile is to fill ours: all of its solid part, and for a small picture, which is blown up, what is inside its own
/// border, so that the rim is ours and not a fuzzy band of the picture's.
fn inside_border(raw: &Image, solid: Rect) -> Rect {
    let (left, top, right, bottom) = solid;
    let inner = (right - left).min(bottom - top);
    let border = if inner <= SMALL { border_of(raw, solid) } else { 0 };
    if border > 0 && inner > 2 * border + 18 { inset(solid, border + 1) } else { solid }
}

/// The canvas of a picture that is a tile: the part `solid` of it, cut to our shape. Nothing in the shape is left see-through: where the
/// picture has nothing there is the colour of its edge.
fn fill(raw: &Image, solid: Rect) -> Image {
    let side = side_filled_by(solid);
    let (shape, rim) = (Shape::of(side), Rim::of(side, None));
    let (dx, dy) = offset(solid, side);
    // How far from the rim the picture is looked at for what it leaves out: the corners of a tile rounder than ours, and its own soft edge.
    let zone = repair_zone(&shape, &rim);
    let ground = edge_colour(raw, solid);
    let ground_bgr = [ground[2], ground[1], ground[0]].map(|c| (c + 0.5) as u32);
    let mut canvas = Image::new(side, side);
    for y in 0..side {
        let down = shape.down(y);
        let (first, end) = shape.flat(y, zone);
        let sy = i64::from(y) + dy;
        // What is far from the rim is the picture as it is, when the picture reaches that far.
        let whole = first < end
            && (0..i64::from(raw.height)).contains(&sy)
            && i64::from(first) + dx >= 0
            && i64::from(end) + dx <= i64::from(raw.width);
        if whole {
            let from = (sy * i64::from(raw.width) + i64::from(first) + dx) as usize * 4;
            let to = ((y * side + first) * 4) as usize;
            let length = (end - first) as usize * 4;
            canvas.bgra[to..to + length].copy_from_slice(&raw.bgra[from..from + length]);
            // What is not wholly there has the colour of the edge behind it.
            for pixel in canvas.bgra[to..to + length].chunks_exact_mut(4).filter(|pixel| pixel[3] != 255) {
                let (a, behind) = (u32::from(pixel[3]), u32::from(255 - pixel[3]));
                for k in 0..3 {
                    pixel[k] = (u32::from(pixel[k]).min(a) + (ground_bgr[k] * behind + 127) / 255).min(255) as u8;
                }
                pixel[3] = 255;
            }
        }
        for x in shape.round(y, if whole { zone } else { f32::INFINITY }, side) {
            let depth = -shape.distance(x, y);
            let cover = (depth + 0.5).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let sx = i64::from(x) + dx;
            let seen = |sx: i64, sy: i64| {
                let inside = (0..i64::from(raw.width)).contains(&sx) && (0..i64::from(raw.height)).contains(&sy);
                inside.then(|| ((sy as u32 * raw.width + sx as u32) * 4) as usize).filter(|i| raw.bgra[i + 3] >= 250)
            };
            // Where the picture has none, the colour next to it, toward the middle.
            let found = seen(sx, sy).or_else(|| {
                let (to_x, to_y) = (shape.centre - x as f32 - 0.5, shape.centre - y as f32 - 0.5);
                let step = 1.0 / to_x.hypot(to_y).max(1.0);
                (1..=(shape.half * 0.5) as i64).find_map(|n| seen(sx + (to_x * step * n as f32).round() as i64, sy + (to_y * step * n as f32).round() as i64))
            });
            let colour = found.map_or(ground, |i| [raw.bgra[i + 2], raw.bgra[i + 1], raw.bgra[i]].map(f32::from));
            let at = ((y * side + x) * 4) as usize;
            canvas.bgra[at..at + 4].copy_from_slice(&premultiplied(rim.over(colour, depth, down), cover));
        }
    }
    canvas
}

/// Puts `over`, a pixel with its colour multiplied by its alpha, on `under`. A pixel can hold more colour than alpha, since a picture from the
/// shell is not always premultiplied; that is cut to what alpha allows, as the converter that scales the canvas does it.
fn put(under: &mut [u8], over: &[u8]) {
    match over[3] {
        0 => {}
        255 => under.copy_from_slice(over),
        a => {
            let behind = u32::from(255 - a);
            for k in 0..4 {
                under[k] = (u32::from(over[k].min(a)) + (u32::from(under[k]) * behind + 127) / 255).min(255) as u8;
            }
        }
    }
}

/// The canvas of a drawing on a tile of its own: the part `body` of the picture, as large as it is, on a tile sized to it. The whole picture is
/// drawn, so that a soft shadow round the body runs out by itself; only the rim of the tile cuts it.
fn lay(raw: &Image, body: Rect, ground: Ground) -> Image {
    let side = side_under(raw, body);
    let (shape, rim) = (Shape::of(side), Rim::of(side, Some(ground)));
    let (dx, dy) = offset(body, side);
    let zone = 2.0 * rim.width + 1.0;
    let (top_colour, bottom_colour) = ground.ends();
    let mut canvas = Image::new(side, side);
    for y in 0..side {
        let down = shape.down(y);
        let base = [0, 1, 2].map(|k| mix(top_colour[k], bottom_colour[k], down));
        let (first, end) = shape.flat(y, zone);
        if first < end {
            let at = ((y * side + first) * 4) as usize;
            run(&mut canvas.bgra[at..at + (end - first) as usize * 4], premultiplied(base, 1.0));
        }
        for x in shape.round(y, zone, side) {
            let depth = -shape.distance(x, y);
            let cover = (depth + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 {
                let at = ((y * side + x) * 4) as usize;
                canvas.bgra[at..at + 4].copy_from_slice(&premultiplied(rim.over(base, depth, down), cover));
            }
        }
    }
    // The drawing as it is, over the ground: the pixels at least `zone` inside the rim as they are, the others as far as the rim lets them.
    let (left, top, right, bottom) = bounds_over(raw, 0, (0, 0, raw.width, raw.height)).unwrap_or(body);
    let (from, to) = (i64::from(left).max(dx), i64::from(right).min(i64::from(side) + dx));
    let pixel = |sx: i64, sy: u32| ((i64::from(sy) * i64::from(raw.width) + sx) * 4) as usize;
    for sy in top..bottom {
        let y = i64::from(sy) - dy;
        if !(0..i64::from(side)).contains(&y) || from >= to {
            continue;
        }
        let y = y as u32;
        let (first, end) = shape.flat(y, zone);
        let (flat_from, flat_to) = if first < end { (i64::from(first) + dx, i64::from(end) + dx) } else { (to, to) };
        let (flat_from, flat_to) = (flat_from.clamp(from, to), flat_to.clamp(from, to));
        let drawing = &raw.bgra[pixel(flat_from, sy)..pixel(flat_to, sy)];
        let at = ((i64::from(y) * i64::from(side) + flat_from - dx) * 4) as usize;
        for (under, over) in canvas.bgra[at..at + drawing.len()].chunks_exact_mut(4).zip(drawing.chunks_exact(4)) {
            match over[3] {
                0 => {}
                255 => under.copy_from_slice(over),
                _ => put(under, over),
            }
        }
        for sx in (from..flat_from).chain(flat_to..to) {
            let x = (sx - dx) as u32;
            let cover = (0.5 - shape.distance(x, y)).clamp(0.0, 1.0);
            let over = &raw.bgra[pixel(sx, sy)..pixel(sx, sy) + 4];
            if cover > 0.0 && over[3] > 0 {
                let through: [u8; 4] = std::array::from_fn(|k| (f32::from(over[k]) * cover + 0.5) as u8);
                let at = ((y * side + x) * 4) as usize;
                put(&mut canvas.bgra[at..at + 4], &through);
            }
        }
    }
    canvas
}

/// How many times as large a picture is made before its tile is drawn, when its canvas would be `side` pixels wide and `size` are wanted: so
/// that the canvas is at least half as wide again as that. Scaled by less than that, a hairline comes out sharp at one side and soft at another.
fn times(side: u32, size: u32) -> u32 {
    (size + size / 2).div_ceil(side.max(1)).max(1)
}

/// As much of a picture as a canvas `side` pixels wide round `part` needs, `times` as large, and where `part` is in it.
fn closer(raw: &Image, part: Rect, side: u32, times: u32) -> Result<(Image, Rect)> {
    // Two pixels more at each side, so that what is at the edge of the canvas mixes with what is next to it.
    const ROOM: u32 = 2;
    let (dx, dy) = offset(part, side);
    let (dx, dy) = (dx - i64::from(ROOM), dy - i64::from(ROOM));
    let mut near = Image::new(side + 2 * ROOM, side + 2 * ROOM);
    near.blit(raw, -dx as i32, -dy as i32);
    // A picture from the shell can hold more colour than alpha (see `put`), which would spread to the pixels next to it.
    for pixel in near.bgra.chunks_exact_mut(4) {
        let a = pixel[3];
        pixel[..3].iter_mut().for_each(|c| *c = (*c).min(a));
    }
    let at = |place: u32, from: i64| (i64::from(place) - from).max(0) as u32 * times;
    Ok((enlarged(&near, times)?, (at(part.0, dx), at(part.1, dy), at(part.2, dx), at(part.3, dy))))
}

/// The picture of an app on its tile, `size` pixels square, with straight alpha. Fails for a picture of which nothing can be seen:
/// that is no picture, and is answered as one that Windows did not give.
pub fn on_tile(raw: &Image, size: u32) -> Result<Image> {
    let canvas = match plan(raw).ok_or_else(|| Error::from(E_FAIL))? {
        Plan::Fill(solid) => {
            let solid = inside_border(raw, solid);
            let side = side_filled_by(solid);
            match times(side, size) {
                1 => fill(raw, solid),
                times => {
                    let (raw, solid) = closer(raw, solid, side, times)?;
                    // The outer half of its outermost pixels is a soft edge now.
                    fill(&raw, inset(solid, times.div_ceil(2)))
                }
            }
        }
        Plan::Lay(body, ground) => {
            let side = side_under(raw, body);
            match times(side, size) {
                1 => lay(raw, body, ground),
                times => {
                    let (raw, body) = closer(raw, body, side, times)?;
                    lay(&raw, body, ground)
                }
            }
        }
    };
    scale_square(&canvas, 0, 0, canvas.width, size)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::com::ComGuard;

    const SIDE: u32 = 256;
    const RED: [u8; 3] = [200, 30, 30];
    const WHITE: [u8; 3] = [255, 255, 255];
    const DARK: [u8; 3] = [30, 32, 40];
    const CREAM: [u8; 3] = [240, 230, 200];

    /// A 256 px picture of one colour with the given coverage at the middle of each pixel, premultiplied as the shell gives them.
    fn drawn(rgb: [u8; 3], coverage: impl Fn(f64, f64) -> f64) -> Image {
        let mut image = Image::new(SIDE, SIDE);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let a = coverage(f64::from(x) + 0.5, f64::from(y) + 0.5).clamp(0.0, 1.0);
                let [r, g, b] = rgb.map(|c| (f64::from(c) * a + 0.5) as u8);
                let at = ((y * SIDE + x) * 4) as usize;
                image.bgra[at..at + 4].copy_from_slice(&[b, g, r, (a * 255.0 + 0.5) as u8]);
            }
        }
        image
    }

    /// How much of a pixel a rounded rectangle covers (a radius of half the shorter side makes it a circle).
    fn rounded(left: f64, top: f64, right: f64, bottom: f64, radius: f64) -> impl Fn(f64, f64) -> f64 {
        move |x, y| {
            let qx = (x - (left + right) / 2.0).abs() - ((right - left) / 2.0 - radius);
            let qy = (y - (top + bottom) / 2.0).abs() - ((bottom - top) / 2.0 - radius);
            let outside = if qx > 0.0 && qy > 0.0 { qx.hypot(qy) } else { qx.max(qy) };
            (0.5 - (outside - radius)).clamp(0.0, 1.0)
        }
    }

    /// A bold L, the same width as a tile's quarter: no tile, and a shape of its own.
    fn letter(rgb: [u8; 3]) -> Image {
        let (stem, foot) = (rounded(90.0, 50.0, 125.0, 206.0, 0.0), rounded(90.0, 171.0, 190.0, 206.0, 0.0));
        drawn(rgb, move |x, y| stem(x, y).max(foot(x, y)))
    }

    fn tile_of(rgb: [u8; 3], radius: f64) -> Image {
        drawn(rgb, rounded(28.0, 28.0, 228.0, 228.0, radius))
    }

    fn circle(rgb: [u8; 3]) -> Image {
        drawn(rgb, rounded(28.0, 28.0, 228.0, 228.0, 100.0))
    }

    /// The picture with a soft shadow below and round it, which is behind it and at most half as opaque.
    fn with_shadow(image: &Image) -> Image {
        let mut shadow = Image::new(SIDE, SIDE);
        for (to, from) in shadow.bgra.chunks_exact_mut(4).zip(image.bgra.chunks_exact(4)) {
            to[3] = from[3];
        }
        crate::imaging::blur(&mut shadow, 9);
        let mut out = Image::new(SIDE, SIDE);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let at = ((y * SIDE + x) * 4) as usize;
                let below = (y.saturating_sub(5) * SIDE + x) * 4;
                let behind = u32::from(shadow.bgra[below as usize + 3]) / 2;
                let over = &image.bgra[at..at + 4];
                for k in 0..3 {
                    out.bgra[at + k] = over[k];
                }
                out.bgra[at + 3] = (u32::from(over[3]) + behind * u32::from(255 - over[3]) / 255) as u8;
            }
        }
        out
    }

    fn colour_at(image: &Image, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * image.width + x) * 4) as usize;
        [image.bgra[at + 2], image.bgra[at + 1], image.bgra[at], image.bgra[at + 3]]
    }

    fn near(a: [u8; 4], b: [u8; 4], by: u8) -> bool {
        a.iter().zip(b).all(|(a, b)| a.abs_diff(b) <= by)
    }

    #[test]
    fn a_square_and_a_rounded_square_of_any_radius_are_tiles_already() {
        for radius in [0.0, 12.0, 45.0, 80.0] {
            assert_eq!(plan(&tile_of(RED, radius)), Some(Plan::Fill((28, 28, 228, 228))), "radius {radius}");
        }
    }

    #[test]
    fn a_circle_a_ring_and_a_letter_are_not_tiles() {
        let ring = drawn(RED, |x, y| rounded(28.0, 28.0, 228.0, 228.0, 100.0)(x, y) - rounded(68.0, 68.0, 188.0, 188.0, 60.0)(x, y));
        for (what, image) in [("circle", circle(RED)), ("ring", ring), ("letter", letter(RED))] {
            assert!(matches!(plan(&image), Some(Plan::Lay(..))), "{what}");
        }
    }

    #[test]
    fn a_frame_that_is_empty_inside_is_no_tile() {
        let frame = drawn(RED, |x, y| rounded(28.0, 28.0, 228.0, 228.0, 20.0)(x, y) - rounded(60.0, 60.0, 196.0, 196.0, 8.0)(x, y));
        assert!(matches!(plan(&frame), Some(Plan::Lay(..))));
    }

    #[test]
    fn small_differences_in_proportion_still_make_a_tile_and_large_ones_do_not() {
        // Five in a hundred of the longer side is the most.
        assert!(matches!(plan(&drawn(RED, rounded(28.0, 28.0, 228.0, 218.0, 40.0))), Some(Plan::Fill(_))));
        assert!(matches!(plan(&drawn(RED, rounded(28.0, 28.0, 228.0, 217.0, 40.0))), Some(Plan::Lay(..))));
        assert!(matches!(plan(&drawn(RED, rounded(28.0, 80.0, 228.0, 180.0, 20.0))), Some(Plan::Lay(..))), "a wide one");
        assert!(matches!(plan(&drawn(RED, rounded(98.0, 28.0, 158.0, 228.0, 10.0))), Some(Plan::Lay(..))), "a tall one");
    }

    #[test]
    fn a_drawing_that_would_not_be_seen_on_paper_lies_on_ink_and_any_other_on_paper() {
        assert_eq!(plan(&letter(WHITE)), Some(Plan::Lay((90, 50, 190, 206), Ground::Ink)));
        assert_eq!(plan(&letter(DARK)), Some(Plan::Lay((90, 50, 190, 206), Ground::Paper)));
        // A strong colour is right on paper as it is, and so is a light grey that can still be seen.
        assert_eq!(plan(&letter(RED)), Some(Plan::Lay((90, 50, 190, 206), Ground::Paper)));
        assert_eq!(plan(&letter([150, 155, 165])), Some(Plan::Lay((90, 50, 190, 206), Ground::Paper)));
        assert!(matches!(plan(&circle(WHITE)), Some(Plan::Lay(_, Ground::Ink))));
    }

    #[test]
    fn the_edge_of_a_drawing_decides_the_ground_and_not_what_is_inside() {
        // A white ring round a dark middle: its outline is white. A dark ring round a white middle is seen.
        let white_rim = drawn(WHITE, |x, y| rounded(28.0, 28.0, 228.0, 228.0, 100.0)(x, y) - rounded(48.0, 48.0, 208.0, 208.0, 80.0)(x, y));
        let dark_inside = drawn(DARK, rounded(70.0, 70.0, 186.0, 186.0, 58.0));
        let mut both = white_rim;
        for (to, from) in both.bgra.chunks_exact_mut(4).zip(dark_inside.bgra.chunks_exact(4)) {
            if from[3] > 0 {
                to.copy_from_slice(from);
            }
        }
        assert!(matches!(plan(&both), Some(Plan::Lay(_, Ground::Ink))));
        let dark_rim = drawn(DARK, |x, y| rounded(28.0, 28.0, 228.0, 228.0, 100.0)(x, y) - rounded(48.0, 48.0, 208.0, 208.0, 80.0)(x, y));
        assert!(matches!(plan(&dark_rim), Some(Plan::Lay(_, Ground::Paper))));
    }

    #[test]
    fn a_drawing_that_is_see_through_all_over_is_judged_by_its_colour_as_well() {
        let faded = |mut image: Image, share: f64| {
            image.bgra.iter_mut().for_each(|c| *c = (f64::from(*c) * share + 0.5) as u8);
            image
        };
        // Alpha 161 has a body but nothing solid, and 77 not even that.
        for share in [0.63, 0.3] {
            assert_eq!(plan(&faded(letter(WHITE), share)), Some(Plan::Lay((90, 50, 190, 206), Ground::Ink)), "white at {share}");
            assert_eq!(plan(&faded(letter(DARK), share)), Some(Plan::Lay((90, 50, 190, 206), Ground::Paper)), "dark at {share}");
        }
        // Where anything is solid, that alone counts: a dark letter in a white glow is seen on paper.
        let mut glowing = faded(drawn(WHITE, rounded(60.0, 30.0, 220.0, 226.0, 20.0)), 0.63);
        for (to, from) in glowing.bgra.chunks_exact_mut(4).zip(letter(DARK).bgra.chunks_exact(4)) {
            if from[3] > 0 {
                to.copy_from_slice(from);
            }
        }
        assert_eq!(plan(&glowing), Some(Plan::Lay((60, 30, 220, 226), Ground::Paper)));
    }

    #[test]
    fn a_soft_shadow_round_a_picture_is_not_its_edge() {
        // A tile with a shadow is a tile, and it is the tile that is kept.
        assert_eq!(plan(&with_shadow(&tile_of(RED, 57.0))), Some(Plan::Fill((28, 28, 228, 228))));
        // A white letter with a shadow is seen at its own edge, which is white, and the drawing is as large as the letter.
        let shadowed = with_shadow(&letter(WHITE));
        assert!(content_bounds_of(&shadowed).0 < 90, "the shadow reaches beyond the letter");
        assert_eq!(plan(&shadowed), Some(Plan::Lay((90, 50, 190, 206), Ground::Ink)));
        assert_eq!(plan(&with_shadow(&letter(DARK))), Some(Plan::Lay((90, 50, 190, 206), Ground::Paper)));
    }

    fn content_bounds_of(image: &Image) -> (u32, u32, u32, u32) {
        crate::icons::content_bounds(image).unwrap()
    }

    #[test]
    fn nothing_to_see_is_no_picture() {
        assert_eq!(plan(&Image::new(SIDE, SIDE)), None);
        assert!(on_tile(&Image::new(SIDE, SIDE), 64).is_err());
    }

    #[test]
    fn a_picture_that_is_only_faintly_there_is_still_one() {
        let faint = drawn(RED, |x, y| 0.3 * rounded(60.0, 60.0, 196.0, 196.0, 68.0)(x, y));
        assert!(matches!(plan(&faint), Some(Plan::Lay((_, _, _, _), Ground::Paper))));
    }

    /// The first and the last column that holds anything, on the row at `y`.
    fn span(image: &Image, y: u32, over: u8) -> (u32, u32) {
        let row: Vec<u32> = (0..image.width).filter(|x| colour_at(image, *x, y)[3] > over).collect();
        (*row.first().unwrap(), *row.last().unwrap())
    }

    #[test]
    fn the_tile_is_the_same_share_of_the_canvas_whatever_is_on_it() {
        for (what, canvas) in [
            ("a square", fill(&tile_of(RED, 0.0), (28, 28, 228, 228))),
            ("a rounded square", fill(&tile_of(RED, 80.0), (28, 28, 228, 228))),
            ("a circle", lay(&circle(RED), (28, 28, 228, 228), Ground::Paper)),
            ("a letter", lay(&letter(DARK), (90, 50, 190, 206), Ground::Paper)),
            ("a white letter", lay(&letter(WHITE), (90, 50, 190, 206), Ground::Ink)),
        ] {
            assert_eq!((canvas.width, canvas.height), (canvas.width, canvas.width), "{what}");
            let side = f64::from(canvas.width);
            let (first, last) = span(&canvas, canvas.height / 2, 127);
            let wanted = (side * (1.0 - FILL) / 2.0, side * (1.0 + FILL) / 2.0);
            assert!((f64::from(first) - wanted.0).abs() <= 1.0 && (f64::from(last + 1) - wanted.1).abs() <= 1.0, "{what}: {first}..{last} of {side}");
            // Our shape: the corner of the canvas is empty and so is the corner of the tile; the middle of its top edge is not.
            assert_eq!(colour_at(&canvas, 0, 0)[3], 0, "{what}");
            let corner = wanted.0.ceil() as u32 + 1;
            assert_eq!(colour_at(&canvas, corner, corner)[3], 0, "{what}: the corner of the tile is cut");
            assert!(colour_at(&canvas, canvas.width / 2, wanted.0.ceil() as u32 + 3)[3] > 250, "{what}");
        }
    }

    #[test]
    fn a_picture_that_is_a_tile_fills_ours_to_its_edge_with_nothing_round_it() {
        let canvas = fill(&tile_of(RED, 0.0), (28, 28, 228, 228));
        let top = (f64::from(canvas.width) * (1.0 - FILL) / 2.0).ceil() as u32 + 6;
        // Its own colour right up to the rim: no paper between, and not a hairline of anything darker.
        assert!(near(colour_at(&canvas, canvas.width / 2, top), [200, 30, 30, 255], 2));
        assert!(near(colour_at(&canvas, top, canvas.height / 2), [200, 30, 30, 255], 2));
        // The corners of a square are cut to our radius.
        assert_eq!(colour_at(&canvas, top - 4, top - 4)[3], 0);
    }

    #[test]
    fn the_corners_that_a_rounder_tile_leaves_empty_are_filled_with_its_own_colour() {
        // A tile of radius 80 in 200 is rounder than ours (45 in 200), so near our corner it has no picture: that is filled, not left light.
        // The pixel is on the diagonal, 11 or 12 pixels inside our rim and 3 outside the rim of the picture: far enough in to be missed by
        // a repair that looks only a few pixels in.
        let canvas = fill(&tile_of(RED, 80.0), (28, 28, 228, 228));
        let inside = (f64::from(canvas.width) * (1.0 - FILL) / 2.0 + 21.4) as u32;
        assert!(near(colour_at(&canvas, inside, inside), [200, 30, 30, 255], 2), "{:?}", colour_at(&canvas, inside, inside));
    }

    #[test]
    fn paper_goes_from_white_to_pale_grey_and_ink_from_slate_to_darker_slate() {
        let paper = lay(&letter(DARK), (90, 50, 190, 206), Ground::Paper);
        let ink = lay(&letter(WHITE), (90, 50, 190, 206), Ground::Ink);
        let (first, _) = span(&paper, paper.height / 2, 127);
        let x = first + 30;
        let near_top = (f64::from(paper.height) * (1.0 - FILL) / 2.0).ceil() as u32 + 8;
        let near_bottom = paper.height - near_top;
        assert!(near(colour_at(&paper, x, near_top), [255, 255, 255, 255], 6), "{:?}", colour_at(&paper, x, near_top));
        assert!(near(colour_at(&paper, x, near_bottom), [230, 233, 239, 255], 8), "{:?}", colour_at(&paper, x, near_bottom));
        assert!(near(colour_at(&ink, x, near_top), [75, 80, 91, 255], 10), "{:?}", colour_at(&ink, x, near_top));
        assert!(near(colour_at(&ink, x, near_bottom), [38, 42, 50, 255], 10), "{:?}", colour_at(&ink, x, near_bottom));
    }

    #[test]
    fn the_rim_has_a_hairline_of_light_brighter_at_the_top_and_paper_has_a_hairline_of_shade() {
        // A small bar in the middle, which leaves the rows near the rim at the middle of the tile free.
        let bar = |rgb| drawn(rgb, rounded(60.0, 100.0, 196.0, 156.0, 8.0));
        let ink = lay(&bar(WHITE), (60, 100, 196, 156), Ground::Ink);
        let paper = lay(&bar(DARK), (60, 100, 196, 156), Ground::Paper);
        let edge = (f64::from(ink.width) * (1.0 - FILL) / 2.0).ceil() as u32;
        let middle = ink.width / 2;
        // Ink: the rim is lighter than the ink just inside it, and more so at the top than at the bottom.
        let red = |image: &Image, y: u32| i32::from(colour_at(image, middle, y)[0]);
        let (top, below_top) = (red(&ink, edge), red(&ink, edge + 12));
        let (bottom, above_bottom) = (red(&ink, ink.height - 1 - edge), red(&ink, ink.height - 13 - edge));
        assert!(top > below_top + 20, "{top} {below_top}");
        assert!(bottom > above_bottom + 3, "{bottom} {above_bottom}");
        assert!(top - below_top > bottom - above_bottom);
        // Paper: the rim itself is a little darker than the paper inside it, at the bottom and at the top.
        assert!(red(&paper, edge) < red(&paper, edge + 12) - 10);
        assert!(red(&paper, paper.height - 1 - edge) < red(&paper, paper.height - 13 - edge) - 10);
    }

    #[test]
    fn the_drawing_keeps_its_own_pixels_in_the_middle_of_its_tile() {
        let canvas = lay(&letter(RED), (90, 50, 190, 206), Ground::Paper);
        // The middle of the stem of the L, where the picture was drawn red, with nothing mixed in.
        let (shift_x, shift_y) = offset((90, 50, 190, 206), canvas.width);
        let (x, y) = ((107 - shift_x) as u32, (100 - shift_y) as u32);
        assert!(near(colour_at(&canvas, x, y), [200, 30, 30, 255], 1));
        // And it is centred: the same room to the left of the L as to the right of the foot, to a pixel.
        let row = (206 - shift_y - 3) as u32;
        let red = |x: &u32| colour_at(&canvas, *x, row)[0] > 150 && colour_at(&canvas, *x, row)[1] < 100;
        let (first, last) = (0..canvas.width).filter(red).fold((u32::MAX, 0), |(a, b), x| (a.min(x), b.max(x)));
        assert!((i64::from(first) - i64::from(canvas.width - 1 - last)).abs() <= 1, "{first} {last}");
    }

    #[test]
    fn a_drawing_takes_about_three_quarters_of_the_tile_by_its_longer_side() {
        // A bar covers all of its box, so it takes the usual share.
        let all = drawn(RED, rounded(60.0, 90.0, 196.0, 166.0, 6.0));
        let Some(Plan::Lay(body, ground)) = plan(&all) else { panic!("a drawing") };
        let canvas = lay(&all, body, ground);
        let tile = f64::from(canvas.width) * FILL;
        assert!((136.0 / tile - REACH).abs() < 0.02, "{}", 136.0 / tile);
    }

    #[test]
    fn a_drawing_that_covers_little_of_its_box_is_let_to_take_more_but_never_too_much() {
        assert_eq!(reach(1.0), REACH);
        assert_eq!(reach(0.8), REACH);
        assert!(reach(0.6) > reach(0.7) && reach(0.7) > REACH);
        assert!(reach(0.3) > reach(0.6));
        assert_eq!(reach(0.0), MOST_REACH);
        assert_eq!(reach(0.001), MOST_REACH);
        for covered in [0.05, 0.2, 0.5, 0.9, 1.0] {
            assert!((REACH..=MOST_REACH).contains(&reach(covered)), "{covered}");
        }
    }

    #[test]
    fn what_a_drawing_covers_of_its_box_counts_its_transparency() {
        let solid = tile_of(RED, 0.0);
        assert!((covered(&solid, (28, 28, 228, 228)) - 1.0).abs() < 0.01);
        assert!((covered(&circle(RED), (28, 28, 228, 228)) - std::f64::consts::FRAC_PI_4).abs() < 0.02);
        let half = drawn(RED, |x, y| 0.5 * rounded(28.0, 28.0, 228.0, 228.0, 0.0)(x, y));
        assert!((covered(&half, (28, 28, 228, 228)) - 0.5).abs() < 0.02);
    }

    #[test]
    fn every_kind_of_picture_comes_out_on_a_tile_that_is_the_same_to_the_pixel() {
        let _com = ComGuard::multithreaded();
        let pictures = [
            ("square", tile_of(RED, 0.0)),
            ("rounded", tile_of(RED, 57.0)),
            ("rounder", tile_of(RED, 90.0)),
            ("circle", circle(RED)),
            ("letter", letter(DARK)),
            ("white letter", letter(WHITE)),
            ("wide", drawn(RED, rounded(28.0, 70.0, 228.0, 186.0, 14.0))),
            ("tall", drawn(RED, rounded(98.0, 28.0, 158.0, 228.0, 10.0))),
        ];
        for size in [32, 64, 128] {
            for (what, picture) in &pictures {
                let image = on_tile(picture, size).unwrap_or_else(|error| panic!("{what}: {error}"));
                assert_eq!((image.width, image.height), (size, size), "{what}");
                let (first, last) = span(&image, size / 2, 127);
                let (from, to) = (f64::from(size) * (1.0 - FILL) / 2.0, f64::from(size) * (1.0 + FILL) / 2.0);
                assert!((f64::from(first) - from).abs() <= 1.0 && (f64::from(last + 1) - to).abs() <= 1.0, "{what} at {size}: {first}..{last}");
                // Straight alpha at the corner of the picture: nothing there.
                assert_eq!(colour_at(&image, 0, 0)[3], 0, "{what}");
                assert!(colour_at(&image, size / 2, size / 2)[3] > 250, "{what}");
            }
        }
    }

    #[test]
    fn a_tile_that_is_one_already_keeps_its_colour_to_the_rim_after_it_is_scaled() {
        let _com = ComGuard::multithreaded();
        let image = on_tile(&tile_of(RED, 57.0), 64).unwrap();
        // Straight alpha: the colour is the art's wherever the pixel is whole.
        assert!(near(colour_at(&image, 8, 32), [200, 30, 30, 255], 3), "{:?}", colour_at(&image, 8, 32));
        assert!(near(colour_at(&image, 32, 8), [200, 30, 30, 255], 3));
    }

    /// The coverage of `outer` where `inner` does not cover.
    fn without(outer: impl Fn(f64, f64) -> f64, inner: impl Fn(f64, f64) -> f64) -> impl Fn(f64, f64) -> f64 {
        move |x, y| (outer(x, y) - inner(x, y)).clamp(0.0, 1.0)
    }

    /// A bag with a handle: a body that fills the lower part of the box and a handle that reaches the top of it, with nothing between the
    /// posts of the handle.
    fn bag() -> Image {
        let body = rounded(28.0, 70.0, 228.0, 228.0, 30.0);
        let handle = without(rounded(65.0, 28.0, 191.0, 100.0, 30.0), rounded(83.0, 46.0, 173.0, 120.0, 14.0));
        drawn(RED, move |x, y| body(x, y).max(handle(x, y)))
    }

    /// Four petals with a gap between them that crosses the box, so that there is a star-shaped hole in the middle of it.
    fn petals() -> Image {
        let petal = |left: f64, top: f64| rounded(left, top, left + 92.0, top + 92.0, 30.0);
        let four = [petal(28.0, 28.0), petal(136.0, 28.0), petal(28.0, 136.0), petal(136.0, 136.0)];
        drawn(RED, move |x, y| four.iter().map(|petal| petal(x, y)).fold(0.0, f64::max))
    }

    #[test]
    fn a_bag_with_a_handle_is_no_tile_though_something_reaches_each_of_its_sides() {
        assert!(matches!(plan(&bag()), Some(Plan::Lay(..))));
    }

    #[test]
    fn four_petals_with_a_star_between_them_are_no_tile_though_something_reaches_each_of_its_sides() {
        assert!(matches!(plan(&petals()), Some(Plan::Lay(..))));
    }

    #[test]
    fn nothing_in_our_shape_is_left_see_through_and_a_gap_is_the_colour_of_the_edge() {
        let mut image = tile_of(RED, 45.0);
        let mut set = |x: u32, y: u32, bgra: [u8; 4]| {
            let at = ((y * SIDE + x) * 4) as usize;
            image.bgra[at..at + 4].copy_from_slice(&bgra);
        };
        // A hole of a few pixels, and three that are half there (red, premultiplied).
        for (x, y) in (124..130).flat_map(|y| (124..130).map(move |x| (x, y))) {
            set(x, y, [0; 4]);
        }
        for x in 80..83 {
            set(x, 100, [15, 15, 100, 128]);
        }
        let solid = (28, 28, 228, 228);
        assert_eq!(plan(&image), Some(Plan::Fill(solid)));
        let canvas = fill(&image, solid);
        let (dx, dy) = offset(solid, canvas.width);
        for (x, y) in [(126, 126), (81, 100)] {
            let seen = colour_at(&canvas, (x - dx) as u32, (y - dy) as u32);
            assert!(near(seen, [200, 30, 30, 255], 3), "{seen:?} at {x}, {y}");
        }
    }

    /// A white disc with a soft edge and four dots that are half there.
    fn dial() -> Image {
        let dots = [(32.0, 128.0), (224.0, 128.0), (128.0, 32.0), (128.0, 224.0)];
        drawn(WHITE, move |x, y| {
            let disc = ((74.0 - (x - 128.0).hypot(y - 128.0)) / 6.0).clamp(0.0, 1.0);
            let dot = dots.iter().map(|(cx, cy)| if (x - cx).hypot(y - cy) < 5.0 { 0.5 } else { 0.0 }).fold(0.0, f64::max);
            disc.max(dot)
        })
    }

    /// The same picture with the colour of every pixel that is there at its full value, as a picture that was never premultiplied has it.
    fn not_premultiplied(image: &Image) -> Image {
        let mut image = image.clone();
        for pixel in image.bgra.chunks_exact_mut(4).filter(|pixel| pixel[3] > 0) {
            pixel[..3].fill(255);
        }
        image
    }

    #[test]
    fn what_is_half_there_stays_half_there_whether_or_not_the_picture_was_premultiplied() {
        let (premultiplied, straight) = (dial(), not_premultiplied(&dial()));
        let Some(Plan::Lay(body, Ground::Ink)) = plan(&premultiplied) else { panic!("a white dial lies on ink") };
        let (a, b) = (lay(&premultiplied, body, Ground::Ink), lay(&straight, body, Ground::Ink));
        let most = a.bgra.iter().zip(&b.bgra).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(most <= 2, "the two differ by {most}");
        // A dot that is half white over ink is between the two.
        let (dx, dy) = offset(body, a.width);
        for image in [&a, &b] {
            let seen = colour_at(image, (224 - dx) as u32, (128 - dy) as u32);
            assert!((130..190).contains(&seen[0]), "{seen:?}");
        }
    }

    #[test]
    fn a_soft_shadow_is_drawn_whole_and_only_the_rim_of_the_tile_cuts_it() {
        let picture = with_shadow(&letter(DARK));
        let Some(Plan::Lay(body, ground)) = plan(&picture) else { panic!("a letter lies on a tile") };
        let (with, without) = (lay(&picture, body, ground), lay(&letter(DARK), body, ground));
        // The letter ends at 206. A little below that there is shadow, which is drawn.
        let (dx, dy) = offset(body, with.width);
        let at = |canvas: &Image| colour_at(canvas, (140 - dx) as u32, (212 - dy) as u32);
        assert!(at(&with)[0] + 6 < at(&without)[0], "{:?} against {:?}", at(&with), at(&without));
        // A veil over the whole picture reaches past the tile, and is cut by its rim and by nothing else.
        let canvas = lay(&drawn(DARK, |_, _| 0.2), (60, 60, 196, 196), Ground::Paper);
        assert_eq!(colour_at(&canvas, 0, 0)[3], 0);
        assert_eq!(colour_at(&canvas, canvas.width / 2, 0)[3], 0);
        assert!(colour_at(&canvas, canvas.width / 2, canvas.height / 2)[3] > 250);
    }

    /// A small tile of red with a border of cream, three pixels wide, and a pixel between the two where the colours mix: what a small picture
    /// that was blown up has at its edge.
    fn small_with_a_border() -> Image {
        let (outer, inner) = (rounded(104.0, 104.0, 152.0, 152.0, 8.0), rounded(107.0, 107.0, 149.0, 149.0, 5.0));
        let mut image = Image::new(SIDE, SIDE);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let (a, red) = (outer(f64::from(x) + 0.5, f64::from(y) + 0.5), inner(f64::from(x) + 0.5, f64::from(y) + 0.5));
                let mixed = |k: usize| f64::from(CREAM[k]) + (f64::from(RED[k]) - f64::from(CREAM[k])) * red;
                let [r, g, b] = [0, 1, 2].map(|k| (mixed(k) * a + 0.5) as u8);
                let at = ((y * SIDE + x) * 4) as usize;
                image.bgra[at..at + 4].copy_from_slice(&[b, g, r, (a * 255.0 + 0.5) as u8]);
            }
        }
        image
    }

    #[test]
    fn the_border_of_a_small_tile_that_is_blown_up_is_outside_our_cut_and_the_rim_is_ours() {
        let _com = ComGuard::multithreaded();
        let image = on_tile(&small_with_a_border(), 128).unwrap();
        // The tile is about 116 pixels of the 128. Four and a half pixels in from the middle of the top edge is past the hairline.
        let (top, side) = (colour_at(&image, 64, 11), colour_at(&image, 11, 64));
        assert!(near(top, [200, 30, 30, 255], 14) && near(side, [200, 30, 30, 255], 14), "{top:?} {side:?}");
    }

    /// The same drawing 48 pixels wide in the middle of a picture of the usual size, which is what the shell gives for a program that has no
    /// larger one.
    fn tiny(coverage: impl Fn(f64, f64) -> f64, rgb: [u8; 3]) -> Image {
        const TIMES: f64 = 200.0 / 48.0;
        drawn(rgb, move |x, y| {
            // The mean of 16 points of the pixel, since the edge of the large drawing is only one large pixel wide.
            let part = |n: u32| (f64::from(n) + 0.5) / 4.0 - 0.5;
            let points = (0..16).map(|n| coverage((x + part(n % 4) - 128.0) * TIMES + 128.0, (y + part(n / 4) - 128.0) * TIMES + 128.0));
            points.sum::<f64>() / 16.0
        })
    }

    #[test]
    fn a_tiny_picture_lies_on_a_tile_whose_rim_is_as_crisp_as_any_other() {
        let _com = ComGuard::multithreaded();
        let square = || rounded(28.0, 28.0, 228.0, 228.0, 45.0);
        let disc = || rounded(28.0, 28.0, 228.0, 228.0, 100.0);
        let pairs = [
            ("a tile", tiny(square(), RED), drawn(RED, square())),
            ("a circle", tiny(disc(), RED), drawn(RED, disc())),
            ("a white circle", tiny(disc(), WHITE), drawn(WHITE, disc())),
        ];
        for size in [64, 128, 256] {
            for (what, small, large) in &pairs {
                assert_eq!(std::mem::discriminant(&plan(small).unwrap()), std::mem::discriminant(&plan(large).unwrap()), "{what}");
                let (small, large) = (on_tile(small, size).unwrap(), on_tile(large, size).unwrap());
                // How opaque each pixel is shows the outline alone: the two are one tile, whatever the size of the picture was.
                let apart = small.bgra.chunks_exact(4).zip(large.bgra.chunks_exact(4)).map(|(a, b)| a[3].abs_diff(b[3])).max().unwrap();
                assert!(apart <= 40, "{what} at {size}: the outlines are up to {apart} of 255 apart");
            }
        }
    }

    #[test]
    fn a_canvas_is_at_least_half_as_wide_again_as_what_is_wanted_and_no_picture_is_made_larger_for_nothing() {
        // What nearly every app gives, a drawing about 200 pixels wide, is used as it is up to a size of 148.
        assert_eq!([64, 128, 148, 149, 256].map(|size| times(222, size)), [1, 1, 1, 2, 2]);
        for side in 1..=300 {
            for size in 16..=512 {
                let times = times(side, size);
                assert!(side * times >= size + size / 2, "{side} for {size}");
                assert!(times == 1 || side * (times - 1) < size + size / 2, "{side} for {size}");
            }
        }
    }

    #[test]
    fn a_tiny_drawing_is_as_large_and_at_the_same_place_on_its_tile_as_a_large_one() {
        let _com = ComGuard::multithreaded();
        // Off the middle of the picture and wider than high, so that a slip in either direction shows.
        let slab = || rounded(28.0, 60.0, 188.0, 140.0, 20.0);
        let place = |image: &Image| {
            let red = |x: u32, y: u32| colour_at(image, x, y)[0] > 150 && colour_at(image, x, y)[1] < 120;
            let columns = (0..image.width).filter(|x| red(*x, image.height / 2)).collect::<Vec<_>>();
            let rows = (0..image.height).filter(|y| red(image.width / 2, *y)).collect::<Vec<_>>();
            [columns[0], *columns.last().unwrap(), rows[0], *rows.last().unwrap()]
        };
        for size in [64, 128, 256] {
            let small = place(&on_tile(&tiny(slab(), RED), size).unwrap());
            let large = place(&on_tile(&drawn(RED, slab()), size).unwrap());
            assert!(small.iter().zip(large).all(|(a, b)| a.abs_diff(b) <= 1 + size / 128), "at {size}: {small:?} against {large:?}");
        }
    }

    #[test]
    fn colour_where_a_tiny_picture_has_nothing_does_not_spread_into_its_tile() {
        let _com = ComGuard::multithreaded();
        // Every pixel is said to be white, and only its alpha tells the drawing from what is round it: programs really have such pictures.
        let clean = tiny(rounded(28.0, 28.0, 228.0, 228.0, 100.0), WHITE);
        let mut stray = clean.clone();
        stray.bgra.chunks_exact_mut(4).for_each(|pixel| pixel[..3].fill(255));
        let (a, b) = (on_tile(&clean, 128).unwrap(), on_tile(&stray, 128).unwrap());
        let most = a.bgra.iter().zip(&b.bgra).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
        assert!(most <= 3, "the two differ by {most}");
    }

    #[test]
    fn a_picture_of_any_shape_and_at_any_place_gets_its_tile() {
        let _com = ComGuard::multithreaded();
        for (width, height) in [(1, 1), (1, 40), (40, 1), (2, 3), (16, 17), (48, 46), (256, 3), (256, 256)] {
            for (left, top) in [(0, 0), (SIDE - width, SIDE - height), ((SIDE - width) / 2, (SIDE - height) / 2)] {
                let (l, t, r, b) = (f64::from(left), f64::from(top), f64::from(left + width), f64::from(top + height));
                let picture = drawn(RED, rounded(l, t, r, b, 0.0));
                for size in [16, 48, 200] {
                    let image = on_tile(&picture, size).unwrap_or_else(|error| panic!("{width} by {height} at {left}, {top}: {error}"));
                    assert_eq!((image.width, image.height), (size, size));
                    assert_eq!(colour_at(&image, 0, 0)[3], 0, "{width} by {height} at {left}, {top}: the corner is not ours");
                    let middle = colour_at(&image, size / 2, size / 2);
                    assert_eq!(middle[3], 255, "{width} by {height} at {left}, {top}: nothing in the middle");
                }
            }
        }
    }

    #[test]
    #[ignore = "measures time"]
    fn live_one_picture_takes() {
        let _com = ComGuard::multithreaded();
        let time = |what: &str, mut work: Box<dyn FnMut() + '_>| {
            work();
            let began = std::time::Instant::now();
            for _ in 0..40 {
                work();
            }
            println!("  {what}: {:?}", began.elapsed() / 40);
        };
        let pictures = [("tile", tile_of(RED, 57.0)), ("circle", circle(RED)), ("white letter", letter(WHITE))];
        let more = [("shadowed letter", with_shadow(&letter(DARK))), ("tiny tile", tiny(rounded(28.0, 28.0, 228.0, 228.0, 45.0), RED))];
        for (what, picture) in pictures.into_iter().chain(more) {
            println!("{what}");
            for size in [64, 128, 256] {
                time(&format!("all, {size}"), Box::new(|| drop(on_tile(&picture, size).unwrap())));
            }
            time("plan", Box::new(|| assert!(plan(&picture).is_some())));
            let made = plan(&picture).unwrap();
            let canvas = match made {
                Plan::Fill(solid) => fill(&picture, solid),
                Plan::Lay(body, ground) => lay(&picture, body, ground),
            };
            time("canvas", Box::new(|| drop(match made {
                Plan::Fill(solid) => fill(&picture, solid),
                Plan::Lay(body, ground) => lay(&picture, body, ground),
            })));
            time("scale", Box::new(|| drop(scale_square(&canvas, 0, 0, canvas.width, 64).unwrap())));
        }
    }
}
