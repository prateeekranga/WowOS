//! Sands: dunes one behind the other in the haze, seen from a height, without sky or horizon. One picture without layers.

use crate::colour::{Lab, Ramp, Rgb, blend};
use crate::maths::{TAU, bell, exp, mix, pow, sin, step};
use crate::noise::{between, cloud, hash, noise};
use crate::{At, Frame, Order, Scene};

/// Where a dune's long side to the wind ends and its short sheltered side begins, as a part of the way from one dune to the next.
const CREST: f32 = 0.70;

pub struct Sands {
    unit: f32,
    half_high: f32,
    /// From the deepest shade to the crest.
    sand: Ramp,
    haze: Rgb,
    rim: Rgb,
    seed: u32,
    /// How the dunes lie: dunes to a unit of depth, how much they wind, how they lean, and a place of their own.
    close: f32,
    wind: f32,
    lean: f32,
    from: (f32, f32),
}

impl Sands {
    /// The colours: the sheltered side in shade and where light reaches it, the side to the wind, its crest, haze, the light on the crest.
    pub fn new(frame: &Frame, colours: &[Lab], order: &Order) -> Sands {
        let seed = order.seed;
        let side = if hash(8, 1, seed) & 1 == 0 { 1.0 } else { -1.0 };
        Sands {
            unit: frame.unit,
            half_high: frame.half_high,
            sand: Ramp::smooth(&[colours[0], colours[1], colours[2], colours[3]]),
            haze: colours[4].screen(),
            rim: colours[5].screen(),
            seed,
            close: between(seed, 1, 1.00, 1.35),
            wind: between(seed, 2, 0.45, 0.70),
            lean: side * between(seed, 3, 0.10, 0.45),
            from: (between(seed, 4, -40.0, 40.0), between(seed, 5, -40.0, 40.0)),
        }
    }

    /// The ground at a place of the picture: how far to the side and how far away.
    fn ground(&self, u: f32, v: f32) -> (f32, f32) {
        let t = v / (2.0 * self.half_high) + 0.5;
        let away = 1.0 / (t.max(-0.05) + 0.18);
        (u * away, away)
    }

    /// How many dunes away a place of the ground is.
    fn dune(&self, x: f32, y: f32) -> f32 {
        let (x, y) = (x + self.from.0, y + self.from.1);
        self.close * y + self.lean * x + self.wind * cloud(0.42 * x, 0.42 * y, 3, self.seed) + 0.10 * noise(1.3 * x, 1.3 * y, self.seed ^ 0x17)
    }
}

impl Scene for Sands {
    fn pixel(&self, at: &At) -> [f32; 3] {
        let (x, y) = self.ground(at.u, at.v);
        let here = self.dune(x, y);
        // How fast the dunes go by, from one pixel to the next: what is finer than that is not drawn.
        let step_by = 1.0 / self.unit;
        let ((xa, ya), (xb, yb)) = (self.ground(at.u + step_by, at.v), self.ground(at.u, at.v + step_by));
        let (right, down) = (self.dune(xa, ya) - here, self.dune(xb, yb) - here);
        let pixel = (right * right + down * down).sqrt().max(1e-6);
        let phase = here - here.floor();
        let soft = (0.75 * pixel).max(0.0010);
        // The slope sideways decides how much light a side gets.
        let turn = (right / pixel).clamp(-1.0, 1.0);
        // Beyond the crest it is the foot of the next dune that the shade runs out into.
        let up = if phase < CREST { phase / CREST } else { 0.0 };
        let windward = 0.56 + 0.34 * pow(up, 1.35) + 0.16 * turn;
        let fall = ((1.0 - phase) / (1.0 - CREST)).clamp(0.0, 1.0);
        let lee = 0.10 + 0.20 * (1.0 - fall) + 0.10 * turn;
        // The crest is sharp and the foot of the sheltered side runs out softly.
        let shade = step(CREST - soft, CREST + soft, phase) * (1.0 - step(0.80, 1.0, phase));
        let mut level = mix(windward, lee, shade);
        // Ripples across the wind, as long as they are wider than a few pixels.
        let ripples = 1.0 - step(0.10, 0.24, 30.0 * pixel);
        if ripples > 0.0 && shade < 1.0 {
            let (rx, ry) = (x + self.from.0, y + self.from.1);
            let wave = sin(TAU * (30.0 * here + 2.2 * cloud(3.0 * rx, 3.0 * ry, 2, self.seed ^ 0x29)));
            level += 0.030 * wave * ripples * (1.0 - shade);
        }
        level += 0.010 * noise(380.0 * at.u, 380.0 * at.v, self.seed ^ 0x2b);
        let mut colour = self.sand.at(level);
        // The crest catches the light: a fine line on the side to the wind, and a wide faint glow below it.
        let glow = if phase < CREST { 0.30 * exp((phase - CREST) / 0.045) } else { 0.0 };
        let rim = bell(phase - CREST + 1.4 * soft, (0.0030f32).max(1.1 * pixel)) + glow;
        colour = blend(colour, self.rim, (0.80 * rim * (0.55 + 0.45 * turn)).clamp(0.0, 1.0));
        blend(colour, self.haze, 1.0 - step(-0.06, 0.52, at.t))
    }
}
