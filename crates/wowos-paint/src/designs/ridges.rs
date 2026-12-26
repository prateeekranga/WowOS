//! Ridges: a mountain range and hills before it, in the mist of an early or a late hour. The sky is one layer and each ridge another.

use crate::colour::{Lab, Ramp, Rgb, blend};
use crate::field::Field;
use crate::maths::{bell, step};
use crate::noise::{between, cloud, hash, line, line_cloud};
use crate::{At, Frame, Order, Scene, lay};

/// How a ridge lies: how far down (of the height), how high its tops are, how close together, how pointed, and how much it leans.
struct Lie {
    down: f32,
    reach: f32,
    close: f32,
    sharp: f32,
    lean: f32,
    /// How much of it the mist takes at its foot.
    mist: f32,
    /// How high trees stand on it.
    trees: f32,
}

const LIES: [Lie; 7] = [
    Lie { down: 0.545, reach: 0.150, close: 1.35, sharp: 1.0, lean: 0.00, mist: 0.96, trees: 0.0 },
    Lie { down: 0.560, reach: 0.085, close: 1.70, sharp: 0.8, lean: 0.05, mist: 0.94, trees: 0.0 },
    Lie { down: 0.605, reach: 0.070, close: 1.30, sharp: 0.5, lean: -0.07, mist: 0.90, trees: 0.0 },
    Lie { down: 0.660, reach: 0.075, close: 1.05, sharp: 0.4, lean: 0.09, mist: 0.80, trees: 0.0 },
    Lie { down: 0.735, reach: 0.080, close: 0.90, sharp: 0.3, lean: -0.12, mist: 0.62, trees: 0.018 },
    Lie { down: 0.825, reach: 0.080, close: 0.75, sharp: 0.2, lean: 0.14, mist: 0.36, trees: 0.036 },
    Lie { down: 0.930, reach: 0.070, close: 0.60, sharp: 0.1, lean: -0.10, mist: 0.0, trees: 0.070 },
];

pub struct Ridges {
    unit: f32,
    high: f32,
    sky: Ramp,
    glow: Rgb,
    disc: Rgb,
    sun: (f32, f32),
    mist: Rgb,
    ridges: Vec<Ridge>,
    wisps: Field<1>,
}

struct Ridge {
    top: Rgb,
    foot: Rgb,
    /// How far down its edge is in each column, pixels, and how much of a pixel lies along it there.
    edge: Vec<(f32, f32)>,
    wood: Option<Wood>,
    /// Where the mist begins: the same line without trees and crags, or it would hang down in streaks.
    ground: Vec<f32>,
    mist: f32,
}

/// A fir: where its stem stands, how high it is and how wide at its foot, in pixels, and what makes it differ from the next one.
struct Fir {
    x: f32,
    foot: f32,
    tall: f32,
    half: f32,
    seed: u32,
}

/// Rows of branches on a fir.
const ROWS: f32 = 9.0;

/// Firs lower than this, in pixels, are left out: they would be less than a pixel, and on a picture a few pixels high and thousands wide
/// there would be millions of them.
const SMALLEST_FIR: f32 = 0.5;

impl Fir {
    /// Whether a point lies on it. Its branches hang in rows, each a little shorter than the one below, and droop towards their ends.
    fn holds(&self, x: f32, y: f32) -> bool {
        let up = (self.foot - y) / self.tall;
        if !(-0.3..1.0).contains(&up) {
            return false;
        }
        let out = x - self.x;
        let far = out.abs();
        let cone = self.half * (1.0 - up.max(0.0)) * (1.12 - 0.12 * up);
        if far >= cone * 1.12 {
            // The stem ends in a thin tip.
            return far < 0.018 * self.tall * (1.0 - up) + 0.004 * self.tall && up > 0.8;
        }
        let right = i32::from(out > 0.0);
        let along = up * ROWS + 0.75 * far / self.half + ((self.seed >> (4 * right)) & 15) as f32 / 16.0;
        let row = along.floor();
        let part = along - row;
        let reach = if part < 0.16 { part / 0.16 } else { 1.0 - (part - 0.16) / 0.84 };
        let own = 0.80 + 0.32 * ((hash(row as i32, right, self.seed) & 255) as f32 / 255.0);
        far < cone * (0.46 + 0.54 * reach) * own
    }
}

/// The firs on a ridge, from left to right.
struct Wood {
    firs: Vec<Fir>,
    /// For each column the first and the last fir that reach it, and how far up the highest of them ends.
    near: Vec<(u32, u32, f32)>,
}

impl Wood {
    /// Trees `size` pixels high at most on this ground, thicker in some places than in others.
    fn new(ground: &[f32], size: f32, unit: f32, seed: u32) -> Wood {
        let mut firs = Vec::new();
        let mut x = -size;
        let mut index = 0;
        while x < ground.len() as f32 + size {
            let h = hash(index, 3, seed);
            let part = |shift: u32| ((h >> shift) & 255) as f32 / 255.0;
            index += 1;
            let thick = step(-0.45, 0.4, line(x / unit * 7.0, seed ^ 0x2d) + 0.5 * line(x / unit * 23.0, seed ^ 0x35));
            let ground = ground[(x.max(0.0) as usize).min(ground.len() - 1)];
            // Most are of middling height; now and then one stands above the others.
            let tall = size * (0.34 + 0.30 * part(0) + 0.42 * part(8) * part(8) * part(8)) * (0.68 + 0.46 * thick);
            firs.push(Fir { x, foot: ground + 0.10 * tall, tall, half: tall * (0.17 + 0.07 * part(16)), seed: h.rotate_left(9) ^ seed });
            x += size * (0.06 + 0.13 * part(24)) * (2.4 - 1.75 * thick);
        }
        let mut near = vec![(u32::MAX, 0, f32::MAX); ground.len()];
        for (i, fir) in firs.iter().enumerate() {
            let reach = fir.half * 1.2 + 1.0;
            for x in (fir.x - reach).max(0.0) as usize..=((fir.x + reach).max(0.0) as usize).min(ground.len() - 1) {
                let near = &mut near[x];
                *near = (near.0.min(i as u32), i as u32, near.2.min(fir.foot - fir.tall));
            }
        }
        Wood { firs, near }
    }

    /// How much of a pixel they cover.
    fn cover(&self, x: usize, y: f32) -> f32 {
        let (first, last, top) = self.near[x];
        if y < top - 1.0 || first > last {
            return 0.0;
        }
        const POINTS: [(f32, f32); 8] =
            [(0.06, -0.19), (0.31, 0.44), (0.56, 0.06), (0.81, -0.31), (0.19, 0.19), (0.44, -0.44), (0.69, 0.31), (0.94, -0.06)];
        let firs = &self.firs[first as usize..=last as usize];
        let hits = POINTS.iter().filter(|(dx, dy)| firs.iter().any(|fir| fir.holds(x as f32 + dx, y + dy))).count();
        hits as f32 / POINTS.len() as f32
    }
}

/// The average of the `half` values on both sides of each, taken twice, which makes a soft one.
fn smoothed(values: &[f32], half: usize) -> Vec<f32> {
    let once = |list: &[f32]| -> Vec<f32> {
        let mut sums = Vec::with_capacity(list.len() + 1);
        let mut sum = 0.0f64;
        sums.push(sum);
        for v in list {
            sum += f64::from(*v);
            sums.push(sum);
        }
        (0..list.len())
            .map(|i| {
                let reach = half.min(i).min(list.len() - 1 - i);
                ((sums[i + reach + 1] - sums[i - reach]) / (2 * reach + 1) as f64) as f32
            })
            .collect()
    };
    once(&once(values))
}

impl Ridges {
    /// The colours: top of the sky, horizon, glow, sun, far ridge, near ridge, mist.
    pub fn new(frame: &Frame, colours: &[Lab], order: &Order) -> Ridges {
        let seed = order.seed;
        let high = 2.0 * frame.half_high;
        let [top, horizon, glow, disc, far, near, mist] = std::array::from_fn(|i| colours[i]);
        let turn = if hash(1, 1, seed) & 1 == 0 { 1.0 } else { -1.0 };
        let ridges = LIES
            .iter()
            .enumerate()
            .map(|(index, lie)| {
                let k = index as f32 / (LIES.len() - 1) as f32;
                let own = seed.wrapping_add(index as u32 * 7919);
                let shift = between(own, 1, -40.0, 40.0);
                let ground: Vec<f32> = (0..=frame.width)
                    .map(|x| {
                        let u = (x as f32 + 0.5) / frame.unit - frame.half_wide;
                        let along = lie.close * u + shift;
                        // Tops: folded noise has creases, which are what makes a mountain and not a wave.
                        let mut shape = 0.0;
                        let (mut weight, mut scale, mut whole) = (1.0, 1.0, 0.0);
                        for octave in 0..6 {
                            let n = line(along * scale + octave as f32 * 9.7, own ^ (octave * 53));
                            let fold = 1.0 - (n * n + 0.0006 + 0.03 * (1.0 - lie.sharp)).sqrt() * 1.25;
                            let soft = 0.5 + 0.5 * n;
                            shape += weight * (soft + (fold - soft) * lie.sharp);
                            whole += weight;
                            weight *= 0.46;
                            scale *= 2.13;
                        }
                        let hill = 0.35 * line_cloud(0.45 * along, 2, own ^ 0x1f);
                        (lie.down * high - lie.reach * (shape / whole * 1.3 - 0.35 + hill) - turn * lie.lean * u) * frame.unit
                    })
                    .collect();
                let size = lie.trees * frame.unit;
                let wood = (size >= SMALLEST_FIR).then(|| Wood::new(&ground, size, frame.unit, own ^ 0x6b));
                let edge = ground.windows(2).map(|w| (w[0], 1.0 / (1.0 + (w[1] - w[0]) * (w[1] - w[0])).sqrt())).collect();
                let ground = smoothed(&ground, (0.045 * frame.unit) as usize);
                let colour = far.mix(near, k * (1.6 - 0.6 * k));
                Ridge { top: colour.screen(), foot: colour.mix(mist, 0.25).screen(), edge, wood, ground, mist: lie.mist }
            })
            .collect();
        Ridges {
            unit: frame.unit,
            high,
            sky: Ramp::smooth(&[top, top.mix(horizon, 0.42), horizon]),
            glow: glow.screen(),
            disc: disc.screen(),
            sun: (between(seed, 5, 0.22, 0.62) * frame.half_wide * -turn, 0.375 * high - frame.half_high),
            mist: mist.screen(),
            ridges,
            wisps: Field::new(frame, 0.0, |u, v| [cloud(1.6 * u, 5.5 * v, 3, seed ^ 0x4d15)]),
        }
    }
}

impl Ridges {
    /// The layer at `index`: the sky first, then the ridges from the farthest to the nearest.
    fn layer(&self, index: usize, at: &At) -> [f32; 4] {
        if index == 0 {
            let mut sky = self.sky.at(at.t / 0.52);
            let (x, y) = (at.u - self.sun.0, at.v - self.sun.1);
            let far = (x * x + y * y).sqrt();
            // Wide along the horizon, and close around the sun.
            let wide = bell((0.36 * x * x + (at.t - 0.50) * (at.t - 0.50) * 2.4).sqrt(), 0.30);
            sky = blend(sky, self.glow, 0.72 * wide);
            sky = blend(sky, self.glow, 0.55 * bell(far, 0.17));
            let disc = ((0.052 - far) * self.unit + 0.5).clamp(0.0, 1.0);
            let [r, g, b] = blend(sky, self.disc, disc);
            return [r, g, b, 1.0];
        }
        let ridge = &self.ridges[index - 1];
        let y = at.t * self.high * self.unit;
        let (edge, along) = ridge.edge[at.x];
        let mut cover = ((y - edge) * along + 0.5).clamp(0.0, 1.0);
        if let Some(wood) = &ridge.wood
            && cover < 1.0
        {
            cover = cover.max(wood.cover(at.x, y));
        }
        if cover == 0.0 {
            return [0.0; 4];
        }
        let deep = (y - ridge.ground[at.x]) / self.unit;
        let body = blend(ridge.top, ridge.foot, step(0.0, 0.10, deep));
        let mist = ridge.mist * step(-0.005, 0.135, deep) * (0.80 + 0.30 * self.wisps.value(at.u, at.v));
        let [r, g, b] = blend(body, self.mist, mist.clamp(0.0, 1.0));
        [r * cover, g * cover, b * cover, cover]
    }
}

impl Scene for Ridges {
    fn pixel(&self, at: &At) -> [f32; 3] {
        lay(LIES.len() + 1, |index| self.layer(index, at))
    }
}
