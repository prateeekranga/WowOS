//! Shallows: a beach seen from high above, clear water running up on sand. One picture without layers: water, foam and wet sand share one
//! line, and nothing could be moved without the rest.

use crate::colour::{Lab, Ramp, Rgb, blend};
use crate::field::Field;
use crate::maths::{bell, cos, exp, mix, sin, step};
use crate::noise::{between, cloud, hash, noise};
use crate::{At, Frame, Order, Scene};

/// Waves on their way in, the one that has run out on the sand first.
const WAVES: usize = 3;

/// What the field holds at each point: how far up the beach a place is, how uneven the ground is, for each wave where its front is and
/// how much foam it carries there, and how the water draws the foam out of shape.
const LANES: usize = 2 + 2 * WAVES + 2;
const CARRIES: usize = 2 + WAVES;
const DRAWN: usize = 2 + 2 * WAVES;

pub struct Shallows {
    field: Field<LANES>,
    /// From the edge of the water out to deep water.
    water: Ramp,
    wet: Rgb,
    dry: Rgb,
    shade: Rgb,
    foam: Rgb,
    /// How bright the net of light on the bottom is.
    net: f32,
    foamy: f32,
    seed: u32,
}

/// How far a place is from the nearest wall between bubbles, for bubbles around points strewn over a grid with one in each cell.
fn wall(x: f32, y: f32, seed: u32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let point = |i: i32, j: i32| {
        let h = hash(ix as i32 + i, iy as i32 + j, seed);
        (ix + i as f32 + (h & 1023) as f32 / 1023.0 - x, iy + j as f32 + (h >> 10 & 1023) as f32 / 1023.0 - y)
    };
    let mut points = [(0.0f32, 0.0f32); 9];
    let (mut nearest, mut least) = (0, f32::MAX);
    for (n, slot) in points.iter_mut().enumerate() {
        *slot = point(n as i32 % 3 - 1, n as i32 / 3 - 1);
        let far = slot.0 * slot.0 + slot.1 * slot.1;
        if far < least {
            (nearest, least) = (n, far);
        }
    }
    let (px, py) = points[nearest];
    let mut wall = 1.0f32;
    for (n, (qx, qy)) in points.into_iter().enumerate() {
        let (dx, dy) = (qx - px, qy - py);
        let apart = (dx * dx + dy * dy).sqrt();
        // Two bubbles whose middles nearly meet are one bubble.
        if n != nearest && apart > 0.12 {
            wall = wall.min(((px + qx) * dx + (py + qy) * dy) / (2.0 * apart));
        }
    }
    wall.max(0.0)
}

impl Shallows {
    /// The colours: far water, the channel, the shallows, wet sand, dry sand, foam.
    pub fn new(frame: &Frame, colours: &[Lab], order: &Order) -> Shallows {
        let seed = order.seed;
        let [far, channel, shallow, wet, dry, foam] = std::array::from_fn(|i| colours[i]);
        let side = if hash(6, 4, seed) & 1 == 0 { 1.0 } else { -1.0 };
        let lean = (side * between(seed, 1, 8.0, 24.0)).to_radians();
        let (c, s) = (cos(lean), sin(lean));
        let lies = between(seed, 2, 0.26, 0.46) * frame.half_high;
        let bend = between(seed, 3, 0.12, 0.19);
        let field = Field::new(frame, 0.0, |u, v| {
            let up = v * c - u * s - lies + bend * cloud(0.75 * u, 0.75 * v, 2, seed) + 0.030 * cloud(3.0 * u, 3.0 * v, 3, seed ^ 0x21);
            let mut out = [0.0; LANES];
            out[0] = up;
            out[1] = cloud(1.5 * u, 1.5 * v, 3, seed ^ 0x35);
            for wave in 0..WAVES {
                let own = seed ^ (0x51 + 97 * wave as u32);
                // Each front runs beside the shore, a little farther out than the last, and has bays of its own.
                let out_at = [0.0, 0.115, 0.250][wave];
                out[2 + wave] = up + out_at + [0.018, 0.034, 0.050][wave] * cloud(1.9 * u, 1.9 * v, 3, own);
                out[CARRIES + wave] = step(-0.42, 0.30, cloud(5.0 * u, 5.0 * v, 3, own ^ 0x91));
            }
            out[DRAWN] = 0.013 * noise(15.0 * u, 15.0 * v, seed ^ 0x93);
            out[DRAWN + 1] = 0.013 * noise(15.0 * u, 15.0 * v, seed ^ 0x95);
            out
        });
        Shallows {
            field,
            water: Ramp::smooth(&[shallow, shallow.mix(channel, 0.45), channel, channel.mix(far, 0.5), far]),
            wet: wet.screen(),
            dry: dry.screen(),
            shade: channel.mix(wet, 0.4).lighter(-0.14).screen(),
            foam: foam.screen(),
            net: if order.dark { 0.16 } else { 0.34 },
            foamy: if order.dark { 0.62 } else { 0.96 },
            seed,
        }
    }

    /// How much foam of a wave lies at a place, where the field reads `read`. The coarse net alone is enough for the shade that foam throws.
    fn foam(&self, u: f32, v: f32, read: &[f32; LANES], wave: usize, coarse: bool) -> f32 {
        let (x, carries) = (read[2 + wave], read[CARRIES + wave]);
        let trail = [0.060, 0.050, 0.030][wave];
        if x > 0.014 || x < -3.4 * trail {
            return 0.0;
        }
        let own = self.seed ^ (0x91 + wave as u32 * 31);
        // The water breaks up its own front.
        let x = x + 0.0036 * noise(46.0 * u, 46.0 * v, own ^ 0x0b) + 0.0020 * noise(120.0 * u, 120.0 * v, own ^ 0x0d);
        let behind = (-x / trail).max(0.0);
        // The front is sharp on the side of the beach and runs out towards the sea.
        let width = [0.0060, 0.0085, 0.0048][wave] * (0.45 + 0.75 * carries);
        let front = step(0.0016, -0.0010, x) * exp(-(-x).max(0.0) / width) * (0.45 + 0.55 * carries);
        let run = exp(-behind * 1.05) * step(0.0016, -0.0020, x) * carries;
        // Lace so thin that nobody sees it, or whose shade nobody sees, is not worked out: most of the water has none.
        if run < if coarse { 0.16 } else { 0.028 } {
            return front.min(1.0);
        }
        // The lace that a front leaves behind: the walls between bubbles, drawn out of shape by the water, thinner the longer it lies.
        let (u, v) = (u + read[DRAWN], v + read[DRAWN + 1]);
        let old = step(0.0, 1.7, behind);
        let net = |scale: f32, thin: f32, own: u32| 1.0 - step(thin * 0.30, thin, wall(scale * u, scale * v, own));
        let worn = 0.62 + 0.55 * noise(38.0 * u, 38.0 * v, own ^ 0x13);
        let mut lace = net(27.0, mix(0.125, 0.030, old), own) * worn;
        if !coarse {
            if run > 0.07 {
                lace = lace.max(net(64.0, mix(0.170, 0.055, old), own ^ 7) * mix(0.85, 0.30, old) * step(0.07, 0.14, run));
            }
            let fresh = mix(0.70, 0.0, step(0.0, 0.8, behind));
            if fresh > 0.0 {
                lace = lace.max(net(150.0, mix(0.26, 0.10, old), own ^ 11) * fresh);
            }
        }
        ((front + lace * run) * [0.95, 1.0, 0.62][wave]).clamp(0.0, 1.0)
    }
}

impl Scene for Shallows {
    fn pixel(&self, at: &At) -> [f32; 3] {
        let (u, v) = (at.u, at.v);
        let read = self.field.at(&self.field.cell(u, v));
        let (up, uneven) = (read[0], read[1]);
        // The sand, dark where the last wave has just been.
        let grain = 0.016 * noise(410.0 * u, 410.0 * v, self.seed ^ 0x71) + 0.012 * noise(150.0 * u, 150.0 * v, self.seed ^ 0x72) + 0.030 * uneven;
        let dryness = step(0.015, 0.13, up + 0.030 * uneven);
        let mut colour = blend(self.wet, self.dry, dryness).map(|c| c * (1.0 + grain));
        // The front of the first wave is the edge of the water.
        let shore = read[2];
        if shore < 0.004 {
            let deep = (-shore).max(0.0) + 0.05 * uneven * step(0.0, 0.2, -shore);
            let water = self.water.at((deep / 0.66).max(0.0));
            // Thin water shows the sand below it.
            let body = mix(0.18, 1.0, step(0.0, 0.11, -shore));
            let mut lit = blend(colour, water, body);
            // Light that the surface gathers on the bottom: a net of bright lines, gone where it is deep.
            let reach = exp(-(-shore).max(0.0) / 0.17) * step(0.0, 0.05, -shore) * (1.0 - step(0.26, 0.42, -shore));
            if reach > 0.01 {
                let (wx, wy) = (0.05 * noise(4.0 * u, 4.0 * v, self.seed ^ 0x81), 0.05 * noise(4.0 * u, 4.0 * v, self.seed ^ 0x82));
                let line = |scale: f32, own: u32| {
                    let n = 1.0 - noise(scale * (u + wx), scale * (v + wy), self.seed ^ own).abs();
                    let n = n * n * n;
                    n * n * n
                };
                let (wide, close) = (line(8.5, 0x83), line(14.0, 0x84));
                let net = (0.6 * wide + 0.5 * close + 0.5 * wide * close).min(1.0);
                lit = blend(lit, self.foam, self.net * net * reach);
            }
            // Far out only the swell is seen, wide and faint, beside the shore like the waves.
            let swell = noise(1.6 * u + 3.0 * v, 13.0 * shore + 0.8 * uneven, self.seed ^ 0x87);
            lit = blend(lit, if swell > 0.0 { self.foam } else { self.shade }, 0.055 * swell.abs() * step(0.22, 0.50, -shore));
            // A wave that stands up darkens the water before it and lets light through its crest.
            for wave in 1..WAVES {
                let x = read[2 + wave];
                let height = [0.0, 1.0, 0.6][wave];
                lit = blend(lit, self.shade, 0.26 * height * bell(x - 0.012, 0.012));
                lit = blend(lit, self.water.at(0.05), 0.40 * height * bell(x + 0.022, 0.018));
            }
            colour = blend(colour, lit, step(0.004, -0.002, shore));
        }
        for wave in (0..WAVES).rev() {
            let foam = self.foam(u, v, &read, wave, false);
            // Foam lies on the water and throws a little shade on what is beside it.
            if foam < 0.9 {
                let shade = self.foam(u - 0.0020, v - 0.0032, &read, wave, true);
                colour = blend(colour, self.shade, 0.20 * (shade - foam).clamp(0.0, 1.0));
            }
            colour = blend(colour, self.foam, self.foamy * foam);
        }
        colour
    }
}
