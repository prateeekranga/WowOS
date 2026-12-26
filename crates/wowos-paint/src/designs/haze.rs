//! Haze: wide veils of colour that lie over each other. Each has one soft edge that catches the light and fades out on the other side.
//! The ground is one layer and each veil another.

use crate::colour::{Lab, Rgb, blend};
use crate::field::Field;
use crate::maths::{cos, exp, mix, sin, step};
use crate::noise::{between, cloud, noise};
use crate::{At, Frame, Order, Scene, lay};

const VEILS: usize = 5;

/// What a field holds at each point: where the ground's colour runs, and for each veil how far inside it a place is and how far along.
const LANES: usize = 1 + 2 * VEILS;

pub struct Haze {
    ground: [Rgb; 2],
    veils: Vec<Veil>,
    /// The ground's run first, then for each veil how far inside its edge a place is (units) and how far along it (0 to 1).
    field: Field<LANES>,
    dark: bool,
}

struct Veil {
    /// Its colours from one end to the other, and where the light falls on the edge.
    ends: [Rgb; 4],
    lit: Rgb,
    most: f32,
    fade: f32,
}

/// How a veil lies: across it and along it, how far from the middle, how much it bends, and its own number.
struct Lie {
    across: (f32, f32),
    along: (f32, f32),
    place: f32,
    bend: f32,
    own: u32,
}

impl Haze {
    /// The colours: two for the ground, then five for the veils, then the light.
    pub fn new(frame: &Frame, colours: &[Lab], order: &Order) -> Haze {
        let seed = order.seed;
        let lean = between(seed, 1, -58.0, -34.0);
        let reach = frame.half_wide + frame.half_high;
        let lies: Vec<Lie> = (0..VEILS)
            .map(|i| {
                let own = seed.wrapping_add(i as u32 * 4001);
                let angle = (lean + between(own, 2, -26.0, 26.0)).to_radians();
                Lie {
                    across: (-sin(angle), cos(angle)),
                    along: (cos(angle), sin(angle)),
                    place: mix(-0.62, 0.50, (i as f32 + between(own, 3, 0.15, 0.85)) / VEILS as f32) * reach,
                    bend: between(own, 4, -0.38, 0.38),
                    own,
                }
            })
            .collect();
        let veils = lies
            .iter()
            .enumerate()
            .map(|(i, lie)| {
                let next = 2 + (i + 1) % VEILS;
                Veil {
                    ends: std::array::from_fn(|step| colours[2 + i].blend(colours[next], step as f32 * 0.25).screen()),
                    lit: colours[2 + i].mix(colours[7], 0.62).screen(),
                    most: 0.94,
                    fade: between(lie.own, 5, 0.34, 0.62),
                }
            })
            .collect();
        let angle = lean.to_radians();
        let (nx, ny) = (-sin(angle), cos(angle));
        let field = Field::new(frame, 0.0, |u, v| {
            let mut out = [0.0; LANES];
            out[0] = 0.5 + 0.6 * (u * nx + v * ny) / reach.max(0.5) + 0.35 * cloud(0.6 * u, 0.6 * v, 2, seed ^ 0x99);
            for (i, Lie { across: (nx, ny), along: (tx, ty), place, bend, own }) in lies.iter().enumerate() {
                let a = u * tx + v * ty;
                out[1 + 2 * i] =
                    u * nx + v * ny - place - bend * a * a + 0.16 * cloud(0.8 * u, 0.8 * v, 2, *own) + 0.02 * noise(2.6 * u, 2.6 * v, own ^ 0x3b);
                out[2 + 2 * i] = 0.5 + 0.55 * (u * tx + v * ty) / reach.max(0.5) + 0.45 * cloud(0.7 * u, 0.7 * v, 2, own ^ 0x71);
            }
            out
        });
        Haze { ground: [colours[0].screen(), colours[1].screen()], veils, field, dark: order.dark }
    }

    /// The layer at `index` (the ground first, then the veils) where the field reads `read`.
    fn layer(&self, index: usize, read: &[f32; LANES]) -> [f32; 4] {
        if index == 0 {
            let [r, g, b] = blend(self.ground[0], self.ground[1], step(0.0, 1.0, read[0]));
            return [r, g, b, 1.0];
        }
        let veil = &self.veils[index - 1];
        let (deep, along) = (read[2 * index - 1], read[2 * index]);
        // The edge is crisp at one end of the veil and melts at the other.
        let soft = 0.012 + 0.13 * step(0.25, 0.95, along);
        let rise = step(-soft, soft, deep);
        if rise == 0.0 {
            return [0.0; 4];
        }
        let inner = deep.max(0.0);
        let cover = veil.most * rise * exp(-inner / veil.fade);
        let light = if self.dark { 0.55 } else { 0.70 } * exp(-inner / 0.07);
        let run = 3.0 * step(0.1, 0.9, along);
        let part = (run as usize).min(2);
        let colour = blend(blend(veil.ends[part], veil.ends[part + 1], run - part as f32), veil.lit, light);
        [colour[0] * cover, colour[1] * cover, colour[2] * cover, cover]
    }
}

impl Scene for Haze {
    fn pixel(&self, at: &At) -> [f32; 3] {
        let read = self.field.at(&self.field.cell(at.u, at.v));
        lay(VEILS + 1, |index| self.layer(index, &read))
    }
}
