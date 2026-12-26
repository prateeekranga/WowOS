//! Colours. They are written as in a style sheet, mixed in OKLab, where equal steps look equal, and laid over each other in the
//! screen's own values, because that is how Windows lays pictures over each other: so a picture made of layers looks the same
//! whether it is painted in one piece or put together on the screen.

use crate::maths::{cbrt, cos, mix, pow, sin};

/// Red, green and blue as the screen takes them, 0 to 1.
pub type Rgb = [f32; 3];

/// Lightness and two axes of colour.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Lab {
    pub l: f32,
    pub a: f32,
    pub b: f32,
}

pub fn to_linear(c: f32) -> f32 {
    if c <= 0.04045 { c / 12.92 } else { pow((c + 0.055) / 1.055, 2.4) }
}

pub fn to_screen(c: f32) -> f32 {
    if c <= 0.003_130_8 { c.max(0.0) * 12.92 } else { 1.055 * pow(c, 1.0 / 2.4) - 0.055 }
}

/// A colour written as 0xRRGGBB.
pub fn hex(value: u32) -> Lab {
    let part = |shift: u32| to_linear(((value >> shift) & 255) as f32 / 255.0);
    Lab::from_linear([part(16), part(8), part(0)])
}

impl Lab {
    pub fn from_linear([r, g, b]: Rgb) -> Lab {
        let l = cbrt(0.412_221_47 * r + 0.536_332_54 * g + 0.051_445_993 * b);
        let m = cbrt(0.211_903_5 * r + 0.680_699_54 * g + 0.107_396_96 * b);
        let s = cbrt(0.088_302_46 * r + 0.281_718_84 * g + 0.629_978_7 * b);
        Lab {
            l: 0.210_454_26 * l + 0.793_617_8 * m - 0.004_072_047 * s,
            a: 1.977_998_5 * l - 2.428_592_2 * m + 0.450_593_7 * s,
            b: 0.025_904_037 * l + 0.782_771_77 * m - 0.808_675_77 * s,
        }
    }

    pub fn linear(self) -> Rgb {
        let l = self.l + 0.396_337_78 * self.a + 0.215_803_76 * self.b;
        let m = self.l - 0.105_561_346 * self.a - 0.063_854_17 * self.b;
        let s = self.l - 0.089_484_18 * self.a - 1.291_485_5 * self.b;
        let (l, m, s) = (l * l * l, m * m * m, s * s * s);
        [
            4.076_741_7 * l - 3.307_711_6 * m + 0.230_969_93 * s,
            -1.268_438 * l + 2.609_757_4 * m - 0.341_319_4 * s,
            -0.004_196_086 * l - 0.703_418_6 * m + 1.707_614_7 * s,
        ]
    }

    /// As the screen takes it. A colour the screen cannot show loses colourfulness until it can, and keeps its lightness.
    pub fn screen(self) -> Rgb {
        let fits = |c: Rgb| c.iter().all(|v| (-0.0005..=1.0005).contains(v));
        let mut c = self.linear();
        if !fits(c) {
            let (mut low, mut high) = (0.0, 1.0);
            for _ in 0..14 {
                let part = (low + high) / 2.0;
                c = Lab { l: self.l.clamp(0.0, 1.0), a: self.a * part, b: self.b * part }.linear();
                if fits(c) { low = part } else { high = part }
            }
            c = Lab { l: self.l.clamp(0.0, 1.0), a: self.a * low, b: self.b * low }.linear();
        }
        c.map(|v| to_screen(v.clamp(0.0, 1.0)))
    }

    pub fn mix(self, other: Lab, t: f32) -> Lab {
        Lab { l: mix(self.l, other.l, t), a: mix(self.a, other.a, t), b: mix(self.b, other.b, t) }
    }

    /// Between two colours without going grey on the way: as colourful as the two are, on the side of the wheel that lies between them.
    pub fn blend(self, other: Lab, t: f32) -> Lab {
        let middle = self.mix(other, t);
        let strong = |c: Lab| (c.a * c.a + c.b * c.b).sqrt();
        let (is, wanted) = (strong(middle), mix(strong(self), strong(other), t));
        let more = if is > 0.004 { (wanted / is).min(3.0) } else { 1.0 };
        Lab { l: middle.l, a: middle.a * more, b: middle.b * more }
    }

    pub fn lighter(self, by: f32) -> Lab {
        Lab { l: self.l + by, ..self }
    }

    /// Turned round the wheel of hues, in degrees.
    pub fn turned(self, degrees: f32) -> Lab {
        let angle = degrees.to_radians();
        let (s, c) = (sin(angle), cos(angle));
        Lab { l: self.l, a: self.a * c - self.b * s, b: self.a * s + self.b * c }
    }
}

/// A run of colours, mixed in OKLab and written down in 1024 steps.
pub struct Ramp {
    steps: Vec<Rgb>,
}

impl Ramp {
    /// A run through the stops as a smooth curve and not as straight pieces, whose corners the eye finds in a wide gradient.
    pub fn smooth(stops: &[Lab]) -> Ramp {
        let last = stops.len() as i32 - 1;
        let steps = (0..1024)
            .map(|i| {
                let at = i as f32 / 1023.0 * last as f32;
                let cell = (at.floor() as i32).min(last - 1);
                let t = at - cell as f32;
                let p = |k: i32| stops[(cell + k).clamp(0, last) as usize];
                let curve = |f: fn(&Lab) -> f32| {
                    let (a, b, c, d) = (f(&p(-1)), f(&p(0)), f(&p(1)), f(&p(2)));
                    b + 0.5 * t * (c - a + t * (2.0 * a - 5.0 * b + 4.0 * c - d + t * (3.0 * (b - c) + d - a)))
                };
                Lab { l: curve(|c| c.l), a: curve(|c| c.a), b: curve(|c| c.b) }.screen()
            })
            .collect();
        Ramp { steps }
    }

    pub fn at(&self, t: f32) -> Rgb {
        let x = t.clamp(0.0, 1.0) * 1023.0;
        let i = (x as usize).min(1022);
        let f = x - i as f32;
        let (a, b) = (self.steps[i], self.steps[i + 1]);
        [mix(a[0], b[0], f), mix(a[1], b[1], f), mix(a[2], b[2], f)]
    }
}

pub fn blend(a: Rgb, b: Rgb, t: f32) -> Rgb {
    [mix(a[0], b[0], t), mix(a[1], b[1], t), mix(a[2], b[2], t)]
}
