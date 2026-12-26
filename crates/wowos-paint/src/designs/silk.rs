//! Silk: folded cloth in one colour, lit from the side. One layer: a height worked out as a field, and light on its slopes.

use crate::colour::{Lab, Ramp, to_linear, to_screen};
use crate::field::Field;
use crate::maths::{TAU, bell, cos, sin, step};
use crate::noise::{between, cloud};
use crate::{At, Frame, Order, Scene};

pub struct Silk {
    height: Field<1>,
    ramp: Ramp,
    light: [f32; 3],
    /// Half way between the light and the eye, and the direction of the folds.
    middle: [f32; 3],
    along: (f32, f32),
    sheen: f32,
    /// How much light a slope needs before it leaves the darkest colour.
    low: f32,
}

impl Silk {
    pub fn new(frame: &Frame, colours: &[Lab], order: &Order) -> Silk {
        let seed = order.seed;
        let angle = (-22.0 + between(seed, 3, -8.0, 8.0)).to_radians();
        let (s, c) = (sin(angle), cos(angle));
        let (r1, r2) = (between(seed, 1, 0.0, 1.0), between(seed, 2, 0.0, 1.0));
        let wave = |a: f32| sin(TAU * a) + 0.22 * sin(2.0 * TAU * a + 0.9);
        let height = Field::new(frame, 0.0, |u, v| {
            let (x, y) = (u * c + v * s, -u * s + v * c);
            let raw = 1.10 * y + 0.42 * cloud(0.55 * u, 0.55 * v, 3, seed) + 0.10 * cloud(1.7 * u, 1.7 * v, 2, seed ^ 0x31);
            // Pulled together at the tops, which makes folds of cloth out of waves.
            let psi = raw + 0.055 * sin(TAU * raw + 0.6);
            // Calmer towards the bottom, where the dock stands.
            let calm = 1.0 - 0.45 * step(0.45, 1.0, frame.down(v));
            [0.052 * calm * (wave(psi) + 0.36 * wave(2.07 * psi + 0.35 * x + r1) + 0.11 * wave(4.3 * psi - 0.5 * x + r2))]
        });
        let light = unit([-0.42, -0.55, 0.72]);
        Silk {
            height,
            ramp: Ramp::smooth(colours),
            light,
            middle: unit([light[0], light[1], light[2] + 1.0]),
            along: (c, s),
            sheen: 0.10,
            low: if order.dark { -0.05 } else { 0.10 },
        }
    }
}

fn unit(v: [f32; 3]) -> [f32; 3] {
    let long = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / long, v[1] / long, v[2] / long]
}

impl Scene for Silk {
    fn pixel(&self, at: &At) -> [f32; 3] {
        let [z, dx, dy] = self.height.slope(at.u, at.v);
        let n = unit([-dx, -dy, 1.0]);
        let lit = n[0] * self.light[0] + n[1] * self.light[1] + n[2] * self.light[2];
        let base = self.ramp.at(0.86 * step(self.low, 1.04, lit) + 0.14 * (0.5 + z / 0.2));
        let (a, b) = (n[0] - self.middle[0], n[1] - self.middle[1]);
        let (a, b) = (a * self.along.0 + b * self.along.1, -a * self.along.1 + b * self.along.0);
        let sheen = self.sheen * bell(a, 0.30) * bell(b, 0.11);
        base.map(|c| to_screen((to_linear(c) + sheen).min(1.0)))
    }
}
