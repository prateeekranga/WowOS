//! Clear Night: a sky full of stars over dark hills, or the same place shortly before sunrise. The sky is one layer and each hill another.

use crate::colour::{Lab, Ramp, Rgb, blend};
use crate::field::Field;
use crate::maths::{bell, cos, exp, mix, pow, sin, step};
use crate::noise::{between, cloud, hash, line_cloud, noise};
use crate::{At, Frame, Order, Scene, lay};

/// How far down the sky ends, of the height.
const END: f32 = 0.84;

pub struct Night {
    unit: f32,
    high: f32,
    sky: Ramp,
    glow: Rgb,
    /// Where along the horizon the glow is strongest.
    east: f32,
    /// The band of far stars: a place on it and its direction, and its colour.
    band: ((f32, f32), (f32, f32)),
    milk: Rgb,
    heart: Rgb,
    dust: Rgb,
    /// How bright the band and how thick its dust is; at dawn how much thin cloud there is, in long streaks.
    clouds: Field<2>,
    /// The old moon that rises shortly before the sun: where it stands, and from where the sun lights it.
    moon: ((f32, f32), (f32, f32)),
    hills: [Hill; 2],
    seed: u32,
    dark: bool,
}

struct Hill {
    colour: Rgb,
    foot: Rgb,
    /// How far down its edge is in each column, pixels.
    edge: Vec<f32>,
}

impl Night {
    /// The colours: top of the sky, middle, low, the glow, the hill.
    pub fn new(frame: &Frame, colours: &[Lab], order: &Order) -> Night {
        let seed = order.seed;
        let high = 2.0 * frame.half_high;
        let [zenith, middle, low, glow, hill] = std::array::from_fn(|i| colours[i]);
        let side = if hash(5, 2, seed) & 1 == 0 { 1.0 } else { -1.0 };
        let angle = between(seed, 1, 28.0, 52.0).to_radians();
        let place = (between(seed, 2, -0.35, 0.35) * frame.half_wide, between(seed, 3, -0.30, 0.0));
        let edge = |down: f32, tops: f32, close: f32, rough: f32, own: u32| -> Vec<f32> {
            (0..frame.width)
                .map(|x| {
                    let u = (x as f32 + 0.5) / frame.unit - frame.half_wide;
                    (down * high + tops * line_cloud(close * u, 3, own) + rough * line_cloud(34.0 * u, 4, own ^ 0x51)) * frame.unit
                })
                .collect()
        };
        let east = between(seed, 4, -0.62, 0.62) * frame.half_wide;
        // The moon stands above the glow, a little to the side of it, and its lit side looks at the sun below the horizon.
        let (aside, height) = (side * between(seed, 6, 0.16, 0.34), between(seed, 7, 0.36, 0.52));
        let stands = ((east + aside).clamp(-0.74 * frame.half_wide, 0.74 * frame.half_wide), height * high - frame.half_high);
        let (sx, sy) = (east - stands.0, (END + 0.10) * high - frame.half_high - stands.1);
        let far = (sx * sx + sy * sy).sqrt().max(1e-4);
        let moon = (stands, (sx / far, sy / far));
        let hills = [
            Hill {
                colour: hill.mix(low, if order.dark { 0.26 } else { 0.42 }).screen(),
                foot: hill.mix(low, if order.dark { 0.10 } else { 0.62 }).screen(),
                edge: edge(END, 0.075, 0.85, 0.0022, seed ^ 0x1c3),
            },
            Hill { colour: hill.screen(), foot: hill.lighter(-0.02).screen(), edge: edge(0.915, 0.070, 0.60, 0.0040, seed ^ 0x7a5) },
        ];
        Night {
            unit: frame.unit,
            high,
            sky: Ramp::smooth(&[zenith, zenith.mix(middle, 0.55), middle, middle.mix(low, 0.55), low]),
            glow: glow.screen(),
            east,
            band: (place, (cos(angle), side * sin(angle))),
            milk: middle.mix(Lab { l: 0.92, a: 0.004, b: -0.012 }, 0.62).screen(),
            heart: glow.mix(Lab { l: 0.94, a: 0.010, b: 0.012 }, 0.55).screen(),
            dust: zenith.mix(middle, 0.35).screen(),
            clouds: Field::new(frame, 0.0, |u, v| {
                if order.dark {
                    return [cloud(2.2 * u, 2.2 * v, 3, seed ^ 0x2f1), cloud(3.0 * u, 3.0 * v, 3, seed ^ 0x3d7)];
                }
                // Streaks that lie nearly level, drawn out by the wind, and where there are any at all.
                let level = v + side * 0.10 * u + 0.05 * cloud(1.1 * u, 1.1 * v, 2, seed ^ 0x4c1);
                [cloud(1.3 * u + 2.0 * level, 9.0 * level, 3, seed ^ 0x2f1), cloud(0.8 * u, 2.2 * level, 2, seed ^ 0x3d7)]
            }),
            moon,
            hills,
            seed,
            dark: order.dark,
        }
    }

    /// The light of the stars of one grid at a place, and how warm it is. Each cell has one star or none, anywhere in it, and a star
    /// reaches half a cell at most: so the four cells around a place are all that has to be asked.
    fn stars(&self, at: &At, cell: f32, own: u32, dense: f32) -> (f32, f32) {
        let (x, y) = (at.u / cell, at.v / cell);
        let (left, top) = ((x - 0.5).floor(), (y - 0.5).floor());
        let (mut light, mut warm) = (0.0, 0.0);
        for (column, row) in [(left, top), (left + 1.0, top), (left, top + 1.0), (left + 1.0, top + 1.0)] {
            let h = hash(column as i32, row as i32, self.seed ^ own);
            let part = |shift: u32| ((h >> shift) & 1023) as f32 / 1023.0;
            let (dx, dy) = ((x - column - part(0)) * cell, (y - row - part(10)) * cell);
            let far = (dx * dx + dy * dy).sqrt();
            if far >= 0.5 * cell {
                continue;
            }
            let more = hash(row as i32, column as i32, self.seed ^ own.rotate_left(7));
            if (more >> 16) as f32 / 65_535.0 >= dense {
                continue;
            }
            // Most are faint and a few are bright.
            let bright = (0.050 * pow(1.0 - 0.992 * ((more & 0xffff) as f32 / 65_535.0), -0.80)).min(1.0);
            let true_size = mix(0.00055, 0.00150, bright);
            // Never less than a pixel, or it would flicker from size to size; its light is spread over that pixel instead.
            let size = true_size.max(0.62 / self.unit);
            let mut own_light = bright * (true_size / size) * (true_size / size) * bell(far, size);
            // The brightest have a faint ring of light around them.
            if bright > 0.55 {
                own_light += 0.10 * bright * exp(-far / (0.0030f32).max(size)) * (1.0 - step(0.30, 0.48, far / cell));
            }
            if own_light > light {
                warm = ((h >> 20) & 255) as f32 / 255.0;
            }
            light += own_light;
        }
        (light, warm)
    }

    /// The layer at `index`: the sky, the far hill, the near one.
    fn layer(&self, index: usize, at: &At) -> [f32; 4] {
        if index == 0 {
            let [r, g, b] = self.sky(at);
            return [r, g, b, 1.0];
        }
        let hill = &self.hills[index - 1];
        let y = at.t * self.high * self.unit;
        let cover = (y - hill.edge[at.x] + 0.5).clamp(0.0, 1.0);
        if cover == 0.0 {
            return [0.0; 4];
        }
        let [r, g, b] = blend(hill.colour, hill.foot, step(0.0, 0.16, (y - hill.edge[at.x]) / self.unit));
        [r * cover, g * cover, b * cover, cover]
    }

    /// The sky with the old moon in it: a thin bright edge, the rest of its disc barely to be seen, and the morning star not far from it.
    fn moonlight(&self, sky: Rgb, at: &At) -> Rgb {
        const SIZE: f32 = 0.030;
        let ((mx, my), (sx, sy)) = self.moon;
        let (x, y) = (at.u - mx, at.v - my);
        let far = (x * x + y * y).sqrt();
        let pixel = 1.0 / self.unit;
        let mut sky = blend(sky, [1.0, 1.0, 1.0], 0.16 * exp(-far / 0.05));
        // Where the light ends on a ball that is lit from the side is a half ellipse: narrower than the disc by how much of it is lit.
        let (along, across) = (x * sx + y * sy, y * sx - x * sy);
        let half = (SIZE * SIZE - across * across).max(0.0).sqrt();
        let inside = ((SIZE - far) / pixel + 0.5).clamp(0.0, 1.0);
        let lit = ((along - 0.76 * half) / pixel + 0.5).clamp(0.0, 1.0);
        sky = blend(sky, [1.0, 1.0, 1.0], 0.055 * inside);
        sky = blend(sky, [1.0, 0.995, 0.97], 0.96 * inside * lit);
        // The star stands higher and nearer to the middle of the picture, so that no display cuts it off.
        let (dx, dy) = (at.u - mx + 2.4 * SIZE * mx.signum(), at.v - my + 2.7 * SIZE);
        let star = (dx * dx + dy * dy).sqrt();
        let size = (0.0019f32).max(0.7 * pixel);
        blend(sky, [1.0, 1.0, 1.0], (0.95 * bell(star, size) + 0.14 * exp(-star / 0.007)).min(1.0))
    }

    fn sky(&self, at: &At) -> Rgb {
        let mut sky = self.sky.at(at.t / END);
        let ((px, py), (dx, dy)) = self.band;
        let (x, y) = (at.u - px, at.v - py);
        let off = y * dx - x * dy;
        let [thick, dust] = self.clouds.at(&self.clouds.cell(at.u, at.v));
        let low = 1.0 - step(0.50, 0.80, at.t);
        let band = bell(off, 0.17) * (0.62 + 0.75 * thick).clamp(0.0, 1.3) * low;
        if self.dark {
            let fine = 0.35 * noise(26.0 * at.u, 26.0 * at.v, self.seed ^ 0x61) + 0.25 * noise(53.0 * at.u, 53.0 * at.v, self.seed ^ 0x62);
            sky = blend(sky, self.milk, (0.34 * band * (1.0 + 0.60 * fine)).clamp(0.0, 1.0));
            // The heart of the band is a little warmer and brighter, and dust lies before it.
            sky = blend(sky, self.heart, (0.22 * bell(off, 0.065) * (0.75 + 0.8 * thick) * low).clamp(0.0, 1.0));
            sky = blend(sky, self.dust, 0.70 * step(0.02, 0.55, dust + 0.25 * fine) * bell(off + 0.018, 0.070) * low);
        }
        // The light that comes over the horizon, strongest at one place.
        let (down, side) = ((at.t - END) / 0.20, (at.u - self.east) / 0.62);
        let glow = exp(-down * down) * (0.42 + 0.58 * exp(-side * side));
        sky = blend(sky, self.glow, if self.dark { 0.62 } else { 0.90 } * glow);
        if !self.dark {
            // Thin cloud, lit from below: the colour of the glow low down, nearly white higher up.
            let streaks = step(0.02, 0.85, thick) * step(-0.25, 0.55, dust) * step(0.10, 0.34, at.t) * (1.0 - step(0.74, 0.84, at.t));
            let warm = blend([1.0, 1.0, 1.0], self.glow, 0.35 + 0.60 * step(0.30, 0.75, at.t));
            sky = blend(sky, warm, 0.62 * streaks);
            sky = self.moonlight(sky, at);
        }
        let clear = 1.0 - step(0.46, 0.76, at.t);
        if clear > 0.0 {
            let grids: &[(f32, u32, f32)] = if self.dark {
                &[(0.052, 0x11, 0.55), (0.024, 0x22, 0.50), (0.012, 0x33, 0.42 + 0.40 * band), (0.0062, 0x44, 0.10 + 0.75 * band)]
            } else {
                &[(0.075, 0x11, 0.30)]
            };
            for (index, &(cell, own, dense)) in grids.iter().enumerate() {
                let (light, warm) = self.stars(at, cell, own, dense);
                let most = [1.0, 0.85, 0.55, 0.40][index] * if self.dark { 1.0 } else { 0.60 };
                let light = (light * most * 1.6).min(1.0) * clear;
                if light > 0.002 {
                    let colour = blend([0.80, 0.88, 1.0], [1.0, 0.90, 0.78], warm * warm);
                    sky = blend(sky, colour, light);
                }
            }
        }
        sky
    }
}

impl Scene for Night {
    fn pixel(&self, at: &At) -> [f32; 3] {
        lay(3, |index| self.layer(index, at))
    }
}
