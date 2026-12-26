//! Ribbons: bands of thin coloured glass that turn over themselves on their way across a quiet ground. The ground is one layer and each
//! ribbon, with the soft shadow it throws, another.

use crate::colour::{Lab, Rgb, blend};
use crate::field::Field;
use crate::maths::{PI, TAU, bell, cos, exp, mix, sin, step};
use crate::noise::{between, cloud, hash};
use crate::{At, Frame, Order, Scene, lay};

const RIBBONS: usize = 5;

/// Cuts through a ribbon to a unit of its length, and the most there may be of them (a picture thousands of times longer than high).
const CUTS: f32 = 1024.0;
const MOST_CUTS: usize = 65_536;

pub struct Ribbons {
    unit: f32,
    ground: [Rgb; 2],
    /// Where the ground's colour runs.
    run: Field<1>,
    /// The direction the ribbons run in.
    along: (f32, f32),
    /// Half the length the cuts are worked out for, and how many there are to a unit.
    reach: f32,
    cuts: f32,
    ribbons: Vec<Ribbon>,
    shade: Rgb,
    /// How strong shadows and lights are.
    shadow: f32,
    light: f32,
}

struct Ribbon {
    cuts: Vec<Cut>,
    /// Its colour from one end to the other, on the side that is turned to the eye and on its back.
    front: [Rgb; 2],
    back: [Rgb; 2],
    lit: Rgb,
    /// How far its edge melts: those at the back are out of focus.
    soft: f32,
    most: f32,
}

/// A ribbon where one line crosses it.
#[derive(Clone, Copy)]
struct Cut {
    /// Where its middle lies and how far its edges are from there.
    middle: f32,
    half: f32,
    /// How it is turned: 1 with its front to the eye, 0 seen from the side, -1 with its back to the eye.
    turn: f32,
    /// What a step along it is in length: more than 1 where it climbs.
    long: f32,
}

impl Ribbons {
    /// The colours: two for the ground, then one for each ribbon.
    pub fn new(frame: &Frame, colours: &[Lab], order: &Order) -> Ribbons {
        let seed = order.seed;
        let side = if hash(3, 9, seed) & 1 == 0 { 1.0 } else { -1.0 };
        let lean = (side * between(seed, 1, 10.0, 24.0)).to_radians();
        let along = (cos(lean), sin(lean));
        let reach = frame.half_wide + frame.half_high;
        let count = ((2.0 * reach * CUTS) as usize + 2).min(MOST_CUTS);
        let cuts = (count - 1) as f32 / (2.0 * reach);
        let ribbons = (0..RIBBONS)
            .map(|i| {
                let own = seed.wrapping_add(i as u32 * 5003);
                let k = i as f32 / (RIBBONS - 1) as f32;
                // From the back to the front they lie lower, each somewhere in its own part of the height.
                let lies = mix(-0.30, 0.26, (i as f32 + between(own, 1, 0.1, 0.9)) / RIBBONS as f32);
                let (swing, often, start) = (between(own, 2, 0.07, 0.14), between(own, 3, 0.26, 0.46), between(own, 4, 0.0, 1.0));
                let (turns, first) = (between(own, 5, 0.34, 0.62), between(own, 6, 0.0, 1.0));
                let wide = mix(0.085, 0.150, between(own, 7, 0.0, 1.0));
                let list = |s: f32| {
                    let middle = lies + swing * (sin(TAU * (often * s + start)) + 0.30 * sin(TAU * (2.3 * often * s + 3.0 * start)));
                    let turn = cos(PI * (turns * s + first) + 0.7 * sin(TAU * (0.6 * turns * s + start)));
                    (middle, turn)
                };
                let cuts = (0..count)
                    .map(|n| {
                        let s = n as f32 / cuts - reach;
                        let (middle, turn) = list(s);
                        let slope = (list(s + 0.002).0 - list(s - 0.002).0) / 0.004;
                        // Seen from the side it is still as thick as glass is.
                        Cut { middle, half: wide * (0.0036 + turn * turn).sqrt(), turn, long: (1.0 + slope * slope).sqrt() }
                    })
                    .collect();
                let (own_colour, next) = (colours[2 + i], colours[2 + (i + 1) % RIBBONS]);
                let ends = [own_colour, own_colour.blend(next, 0.55)];
                let back = if order.dark { -0.16 } else { -0.07 };
                Ribbon {
                    cuts,
                    front: ends.map(Lab::screen),
                    back: ends.map(|c| c.lighter(back).screen()),
                    lit: own_colour.mix(Lab { l: 1.0, a: 0.0, b: 0.0 }, 0.72).screen(),
                    soft: 0.020 * (1.0 - k) * (1.0 - k),
                    most: mix(0.52, 0.80, k),
                }
            })
            .collect();
        let deepest = if order.dark { colours[0].lighter(-0.08) } else { colours[0].mix(colours[5], 0.35).lighter(-0.34) };
        Ribbons {
            unit: frame.unit,
            ground: [colours[0].screen(), colours[1].screen()],
            run: Field::new(frame, 0.0, |u, v| {
                [0.5 + 0.55 * (u * along.1 + v * along.0) + 0.30 * u + 0.16 * cloud(0.7 * u, 0.7 * v, 2, seed ^ 0x99)]
            }),
            along,
            reach,
            cuts,
            ribbons,
            shade: deepest.screen(),
            shadow: if order.dark { 0.55 } else { 0.20 },
            light: if order.dark { 0.75 } else { 0.95 },
        }
    }

    /// The layer at `index` (the ground first, then the ribbons from the back to the front) at a place `s` along and `y` across them.
    fn layer(&self, index: usize, at: &At, s: f32, y: f32) -> [f32; 4] {
        if index == 0 {
            let [r, g, b] = blend(self.ground[0], self.ground[1], step(0.0, 1.0, self.run.value(at.u, at.v)));
            return [r, g, b, 1.0];
        }
        let ribbon = &self.ribbons[index - 1];
        let cut = ribbon.cut((s + self.reach) * self.cuts);
        // How far inside its edge a place is, measured straight to the edge.
        let across = y - cut.middle;
        let deep = (cut.half - across.abs()) / cut.long;
        let soft = ribbon.soft.max(0.5 / self.unit);
        let cover = step(-soft, soft, deep);
        let mut out = [0.0f32; 4];
        if cover < 1.0 {
            // The light comes from above, so the shadow lies below, wider and softer the higher the ribbon is.
            let away = ((across - 0.020).abs() - cut.half).max(0.0) / cut.long;
            let shadow = self.shadow * exp(-away / 0.030) * (1.0 - cover);
            if shadow > 0.002 {
                out = [self.shade[0] * shadow, self.shade[1] * shadow, self.shade[2] * shadow, shadow];
            }
        }
        if cover > 0.0 {
            let part = step(-0.9, 0.9, s);
            let front = blend(ribbon.front[0], ribbon.front[1], part);
            let back = blend(ribbon.back[0], ribbon.back[1], part);
            // Which of its sides is seen changes where it stands on edge, over a short stretch.
            let mut colour = blend(back, front, step(-0.10, 0.10, cut.turn));
            let edge_on = 1.0 - cut.turn * cut.turn;
            // Glass is clearest where one looks straight through it, and it is curved: one edge is dense and the other nearly clear.
            let e = across / cut.half * (2.0 * step(-0.22, 0.22, cut.turn) - 1.0);
            let dense = step(-1.1, 1.05, e);
            let body = mix(ribbon.most * mix(0.34, 1.0, dense), ribbon.most, edge_on);
            let rim = bell(deep - 0.0022 - ribbon.soft, 0.0022 + ribbon.soft);
            let sheen = bell(e - 0.34, 0.30) * step(0.20, 0.95, cut.turn.abs());
            let light = (mix(0.42, 0.80, dense) * rim + 0.30 * sheen + 0.26 * edge_on * edge_on).min(1.0) * self.light;
            colour = blend(colour, ribbon.lit, light);
            let body = (body + (1.0 - body) * 0.75 * light) * cover;
            for (value, part) in out.iter_mut().zip(colour) {
                *value += part * body;
            }
            out[3] += body;
        }
        out
    }
}

impl Ribbon {
    /// The cut at a place between two that were worked out.
    fn cut(&self, at: f32) -> Cut {
        let at = at.clamp(0.0, (self.cuts.len() - 1) as f32 - 0.001);
        let i = at as usize;
        let (a, b, t) = (&self.cuts[i], &self.cuts[i + 1], at - i as f32);
        Cut { middle: mix(a.middle, b.middle, t), half: mix(a.half, b.half, t), turn: mix(a.turn, b.turn, t), long: mix(a.long, b.long, t) }
    }
}

impl Scene for Ribbons {
    fn pixel(&self, at: &At) -> [f32; 3] {
        let (s, y) = (at.u * self.along.0 + at.v * self.along.1, at.v * self.along.0 - at.u * self.along.1);
        lay(RIBBONS + 1, |index| self.layer(index, at, s, y))
    }
}
