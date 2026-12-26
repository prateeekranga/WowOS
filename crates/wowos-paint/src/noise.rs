//! Smooth random fields.

use crate::maths::{TAU, cos, sin};
use std::sync::OnceLock;

/// Mixes three numbers into one that looks random.
pub fn hash(x: i32, y: i32, seed: u32) -> u32 {
    let mut h = seed ^ (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^ (h >> 15)
}

/// A number from 0 to just under 1 for a seed and a place in a list.
pub fn pick(seed: u32, index: u32) -> f32 {
    (hash(index as i32, 0x5bd1, seed) >> 8) as f32 / 16_777_216.0
}

/// The same between two bounds.
pub fn between(seed: u32, index: u32, low: f32, high: f32) -> f32 {
    low + (high - low) * pick(seed, index)
}

fn directions() -> &'static [[f32; 2]; 256] {
    static TABLE: OnceLock<[[f32; 2]; 256]> = OnceLock::new();
    TABLE.get_or_init(|| std::array::from_fn(|i| [cos(TAU * i as f32 / 256.0), sin(TAU * i as f32 / 256.0)]))
}

fn fade(t: f32) -> f32 {
    t * t * t * (t * (t * 6.0 - 15.0) + 10.0)
}

/// Gradient noise: about -1 to 1, 0 on the average, with features one unit wide.
pub fn noise(x: f32, y: f32, seed: u32) -> f32 {
    let table = directions();
    let (fx, fy) = (x.floor(), y.floor());
    let (ix, iy) = (fx as i32, fy as i32);
    let (dx, dy) = (x - fx, y - fy);
    let corner = |cx: i32, cy: i32| {
        let g = table[(hash(ix + cx, iy + cy, seed) & 255) as usize];
        g[0] * (dx - cx as f32) + g[1] * (dy - cy as f32)
    };
    let (u, v) = (fade(dx), fade(dy));
    let top = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * u;
    let bottom = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * u;
    (top + (bottom - top) * v) * 1.414
}

/// Several octaves of it, each half as wide and half as strong as the one before. About -1 to 1.
pub fn cloud(x: f32, y: f32, octaves: u32, seed: u32) -> f32 {
    let (mut sum, mut weight, mut scale, mut whole) = (0.0, 1.0, 1.0, 0.0);
    for i in 0..octaves {
        // Each octave from a place of its own, or their zeros would all meet at the origin.
        let shift = i as f32 * 17.31 + 0.37;
        sum += weight * noise(x * scale + shift, y * scale - shift, seed.wrapping_add(i * 101));
        whole += weight;
        weight *= 0.5;
        scale *= 2.0;
    }
    sum / whole * 1.25
}

/// The same along a line.
pub fn line(x: f32, seed: u32) -> f32 {
    noise(x, 0.5, seed)
}

pub fn line_cloud(x: f32, octaves: u32, seed: u32) -> f32 {
    cloud(x, 0.5, octaves, seed)
}
