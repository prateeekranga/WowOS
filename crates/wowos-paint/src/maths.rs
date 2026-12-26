//! The few functions the designs need, written out here so that a seed gives the same bytes on every computer: what the standard
//! library calls for sines and powers is the system's and differs between versions. Plain sums, products and roots do not.

pub const PI: f32 = std::f32::consts::PI;
pub const TAU: f32 = std::f32::consts::TAU;

/// 0 below `a`, 1 above `b`, and a soft step between. `a` may be the larger one, which turns it round.
pub fn step(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub fn mix(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}

pub fn sin(x: f32) -> f32 {
    // Into -half turn to half turn, then folded into the quarter where the series is short.
    let turns = f64::from(x) * (1.0 / std::f64::consts::TAU);
    let mut r = (turns - (turns + 0.5).floor()) * std::f64::consts::TAU;
    let quarter = std::f64::consts::FRAC_PI_2;
    if r > quarter {
        r = std::f64::consts::PI - r;
    } else if r < -quarter {
        r = -std::f64::consts::PI - r;
    }
    let s = r * r;
    (r * (1.0 + s * (-1.0 / 6.0 + s * (1.0 / 120.0 + s * (-1.0 / 5040.0 + s * (1.0 / 362_880.0 - s / 39_916_800.0)))))) as f32
}

pub fn cos(x: f32) -> f32 {
    sin(x + PI / 2.0)
}

pub fn exp(x: f32) -> f32 {
    if x < -87.0 {
        return 0.0;
    }
    let y = f64::from(x.min(88.0)) * std::f64::consts::LOG2_E;
    let whole = (y + 0.5).floor();
    let f = (y - whole) * std::f64::consts::LN_2;
    let part = 1.0 + f * (1.0 + f * (0.5 + f * (1.0 / 6.0 + f * (1.0 / 24.0 + f * (1.0 / 120.0 + f / 720.0)))));
    (part * f64::from_bits(((whole as i64 + 1023) as u64) << 52)) as f32
}

/// The natural logarithm of a number above zero.
pub fn ln(x: f32) -> f32 {
    let bits = f64::from(x.max(1e-30)).to_bits();
    let mut power = ((bits >> 52) as i64 - 1023) as f64;
    let mut m = f64::from_bits((bits & 0x000f_ffff_ffff_ffff) | 0x3ff0_0000_0000_0000);
    if m > std::f64::consts::SQRT_2 {
        m *= 0.5;
        power += 1.0;
    }
    let z = (m - 1.0) / (m + 1.0);
    let s = z * z;
    (2.0 * z * (1.0 + s * (1.0 / 3.0 + s * (1.0 / 5.0 + s * (1.0 / 7.0 + s * (1.0 / 9.0 + s / 11.0))))) + power * std::f64::consts::LN_2) as f32
}

pub fn pow(x: f32, y: f32) -> f32 {
    if x <= 0.0 { 0.0 } else { exp(ln(x) * y) }
}

pub fn cbrt(x: f32) -> f32 {
    if x < 0.0 { -pow(-x, 1.0 / 3.0) } else { pow(x, 1.0 / 3.0) }
}

/// A soft bump: 1 in the middle, about a third at `width`.
pub fn bell(x: f32, width: f32) -> f32 {
    let a = x / width;
    exp(-a * a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn agrees_with_the_standard_library() {
        for i in -400..400 {
            let x = i as f32 * 0.037;
            assert!((sin(x) - x.sin()).abs() < 2e-6, "sin {x}");
            assert!((cos(x) - x.cos()).abs() < 2e-6, "cos {x}");
            assert!((exp(x) / x.exp() - 1.0).abs() < 1e-5, "exp {x}");
        }
        for i in 1..800 {
            let x = i as f32 * 0.013;
            assert!((ln(x) - x.ln()).abs() < 1e-5, "ln {x}");
            assert!((cbrt(x) - x.cbrt()).abs() < 1e-5, "cbrt {x}");
            assert!((pow(x, 2.4) / x.powf(2.4) - 1.0).abs() < 1e-5, "pow {x}");
        }
    }
}
