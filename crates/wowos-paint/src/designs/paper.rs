//! Cut Paper: sheets of coloured paper with openings, one behind the other, each throwing a soft shadow on those behind it. Every sheet
//! is a layer that carries its own shadow.

use crate::colour::{Lab, Rgb};
use crate::field::Field;
use crate::maths::exp;
use crate::noise::{between, cloud, noise};
use crate::{At, Frame, Order, Scene, lay};

const SHEETS: usize = 7;

pub struct Paper {
    unit: f32,
    sheets: Vec<Sheet>,
    /// For each sheet, in the order of the sheets, how far inside its opening a place is: the sheet lies where it is above its `edge`.
    inside: Field<SHEETS>,
    shade: Rgb,
    depth: f32,
    grain: u32,
}

struct Sheet {
    colour: Rgb,
    rim: Rgb,
    edge: f32,
}

/// Where the shadow of a place on the sheet in front falls from, units.
const FROM: (f32, f32) = (0.012, 0.018);

impl Paper {
    pub fn new(frame: &Frame, colours: &[Lab], order: &Order) -> Paper {
        let seed = order.seed;
        // Every number makes a canyon of its own: how it leans, how far it winds, how often, how wide it is and where it lies.
        let lean = between(seed, 1, -0.34, 0.34);
        let (winds, often) = (between(seed, 2, 0.10, 0.27), between(seed, 3, 0.65, 1.15));
        let (wide, swells) = (between(seed, 4, 0.52, 0.74), between(seed, 5, 0.16, 0.36));
        let lies = between(seed, 6, -0.10, 0.05);
        let inside = Field::new(frame, 0.05, |u, v| {
            // How far from the middle of the canyon, which winds across the picture and is wider in some places than in others.
            let bed = lean * u + winds * cloud(often * u + 3.0, 0.5, 2, seed) + lies;
            let wide = wide + swells * cloud(0.9 * u - 7.0, 0.5, 2, seed ^ 0x33);
            std::array::from_fn(|i| {
                let own = seed.wrapping_add(i as u32 * 6007);
                (v - bed).abs() / wide.max(0.25) + 0.085 * cloud(1.5 * u, 1.5 * v, 2, own) + 0.030 * cloud(3.6 * u, 3.6 * v, 2, own ^ 0x5f)
            })
        });
        let sheets = (0..SHEETS)
            .map(|i| Sheet { colour: colours[i].screen(), rim: colours[i].lighter(0.05).screen(), edge: 0.60 - 0.085 * i as f32 })
            .collect();
        // The shadow has the hue of the sheets: a black one looks like dirt on coloured paper.
        let deepest = if order.dark { colours[1].lighter(-0.06) } else { colours[SHEETS - 1].lighter(-0.20) };
        Paper { unit: frame.unit, sheets, inside, shade: deepest.screen(), depth: if order.dark { 1.0 } else { 0.62 }, grain: seed ^ 0x7b1 }
    }

    /// The layer at `index` (the sheet at the back first), where the fields of the sheets and their slopes are `here`, and `shadowed` gives
    /// them as seen from where the shadow comes from, when that is needed.
    fn layer(&self, index: usize, fibre: f32, here: &[[f32; 3]; SHEETS], shadowed: &mut impl FnMut() -> [[f32; 3]; SHEETS]) -> [f32; 4] {
        // The first layer is the sheet at the back, which has no opening.
        let place = SHEETS - 1 - index;
        let sheet = &self.sheets[place];
        if index == 0 {
            return [sheet.colour[0] * fibre, sheet.colour[1] * fibre, sheet.colour[2] * fibre, 1.0];
        }
        // How far onto the sheet a place is. In the middle of the canyon the slope turns round, so there it is not taken for less than
        // `least`: the shadow would have a crease.
        let far = |[value, across, down]: [f32; 3], least: f32| (value - sheet.edge) / (across * across + down * down).sqrt().max(least);
        let on = far(here[place], 0.05);
        let cover = (on * self.unit + 0.5).clamp(0.0, 1.0);
        // The cut edge catches the light: a fine line just inside.
        let rim = (1.0 - on / 0.0012).clamp(0.0, 1.0);
        let mut out = [0.0; 4];
        if cover < 1.0 {
            let away = (-far(shadowed()[place], 1.6)).max(0.0);
            let shadow = self.depth * (0.36 * exp(-away / 0.034) + 0.20 * exp(-away / 0.008)) * (1.0 - cover);
            for (value, shade) in out.iter_mut().zip(self.shade) {
                *value = shade * shadow;
            }
            out[3] = shadow;
        }
        for (value, (flat, edge)) in out.iter_mut().zip(sheet.colour.iter().zip(sheet.rim)) {
            *value += (flat + (edge - flat) * rim) * fibre * cover;
        }
        out[3] += cover;
        out
    }
}

impl Scene for Paper {
    fn pixel(&self, at: &At) -> [f32; 3] {
        let fibre = 1.0 + 0.010 * noise(310.0 * at.u, 310.0 * at.v, self.grain);
        let here = self.inside.slopes(&self.inside.slope_cell(at.u, at.v));
        // Only a place that a sheet does not cover entirely has a shadow, and there it is read once for all sheets.
        let mut shadowed = None;
        let mut from_the_light = || *shadowed.get_or_insert_with(|| self.inside.slopes(&self.inside.slope_cell(at.u - FROM.0, at.v - FROM.1)));
        lay(SHEETS, |index| self.layer(index, fibre, &here, &mut from_the_light))
    }
}
