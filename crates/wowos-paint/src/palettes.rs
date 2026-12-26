//! The colours of the designs: each has two or three sets (haze four), and each set a light and a dark version.

use crate::order::{Design, Palette};
use std::sync::OnceLock;

/// A set of colours. What the colours are for differs from design to design; see there.
pub(crate) struct Set {
    pub palette: Palette,
    pub light: &'static [u32],
    pub dark: &'static [u32],
}

/// A design as the settings page shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignInfo {
    pub design: Design,
    /// The word in the settings file.
    pub word: &'static str,
    pub palettes: Vec<PaletteInfo>,
    /// Whether the design is good enough to be chosen. One that fails the person's eye on the sheet is left out here and nowhere else.
    pub offered: bool,
}

/// A set of colours as the settings page shows it: a few colours of the light and of the dark picture, for small discs.
#[derive(Clone, Debug, PartialEq)]
pub struct PaletteInfo {
    pub palette: Palette,
    /// The word in the settings file.
    pub word: &'static str,
    /// Colours as 0xRRGGBB, five of them.
    pub light: Vec<u32>,
    pub dark: Vec<u32>,
}

/// Which of a design's colours stand for it on a disc, as places in its list.
fn disc(design: Design) -> [usize; 5] {
    match design {
        // One ground, then four of the veils: a ground alone would be a plain disc.
        Design::Haze => [1, 2, 3, 4, 6],
        // Sky, glow, far ridge, near ridge, and the mist.
        Design::Ridges => [0, 2, 4, 5, 6],
        Design::Silk => [0, 1, 2, 3, 4],
        // The front sheet, three in between, the back one.
        Design::Paper => [0, 2, 3, 4, 6],
        // The five ribbons: the ground is nearly white or nearly black.
        Design::Ribbons => [2, 3, 4, 5, 6],
        // From the top of the sky down to the hill.
        Design::Night => [0, 1, 2, 3, 4],
        // Far water, the channel, the shallows, dry sand, foam.
        Design::Shallows => [0, 1, 2, 4, 5],
        // The side in shade, both parts of the lit side, haze, and the light on the crests.
        Design::Sands => [0, 2, 3, 4, 5],
    }
}

/// Designs that are drawn but not offered, because the person has not judged them yet. None waits now: all eight have been looked at and taken.
const WAITING: [Design; 0] = [];

/// Every design and its sets, in the order the settings page shows them.
pub fn designs() -> &'static [DesignInfo] {
    static TABLE: OnceLock<Vec<DesignInfo>> = OnceLock::new();
    TABLE.get_or_init(|| {
        Design::ALL
            .into_iter()
            .map(|design| {
                let pick = |colours: &[u32]| disc(design).iter().map(|&i| colours[i]).collect();
                let palettes = sets(design)
                    .iter()
                    .map(|set| PaletteInfo { palette: set.palette, word: set.palette.word(), light: pick(set.light), dark: pick(set.dark) })
                    .collect();
                DesignInfo { design, word: design.word(), palettes, offered: !WAITING.contains(&design) }
            })
            .collect()
    })
}

/// The sets of a design. The first is what the design falls back to.
pub(crate) fn sets(design: Design) -> &'static [Set] {
    match design {
        Design::Haze => HAZE,
        Design::Ridges => RIDGES,
        Design::Silk => SILK,
        Design::Paper => PAPER,
        Design::Ribbons => RIBBONS,
        Design::Night => NIGHT,
        Design::Shallows => SHALLOWS,
        Design::Sands => SANDS,
    }
}

/// The set that is drawn for `palette`: that one if the design has it, else the design's first.
pub(crate) fn find(design: Design, palette: Palette) -> &'static Set {
    let sets = sets(design);
    sets.iter().find(|set| set.palette == palette).unwrap_or(&sets[0])
}

// Two for the ground, five veils, the light on their edges.
const HAZE: &[Set] = &[
    Set {
        palette: Palette::Blue,
        light: &[0xF3F8FD, 0xC9E0F7, 0x7DB4F0, 0xA7A6F2, 0xDDA8E6, 0x86B0F4, 0x86D8E2, 0xFFFFFF],
        dark: &[0x050B1C, 0x0B1F47, 0x1457B8, 0x4A2FA6, 0x96368E, 0x2A44BE, 0x0E7F9B, 0xA9D3FF],
    },
    Set {
        palette: Palette::Rose,
        light: &[0xFEF5F0, 0xFAD7D0, 0xF7969F, 0xFAB78A, 0xF8D49A, 0xEBA2D3, 0xBFA2F0, 0xFFFFFF],
        dark: &[0x12060F, 0x35102C, 0xB0244F, 0xCF5230, 0xD98A35, 0x92297A, 0x552AA0, 0xFFD3B8],
    },
    Set {
        palette: Palette::Green,
        light: &[0xF5FAF0, 0xD3EED3, 0x80D3A2, 0xB4DF80, 0xE8E684, 0x74CDBE, 0x86BEE6, 0xFFFFFF],
        dark: &[0x04120F, 0x0A2F2A, 0x0D7A5A, 0x3F8F34, 0x98A02A, 0x0B7470, 0x0D4F7A, 0xD3FFC9],
    },
    Set {
        palette: Palette::Violet,
        light: &[0xF7F3FE, 0xDDD0F8, 0xA98DF2, 0xE08FE0, 0xFA9DB6, 0x8FA2F6, 0x86C8F2, 0xFFFFFF],
        dark: &[0x0A0618, 0x20104A, 0x5B2BC4, 0xAE2FA8, 0xD8456E, 0x3A3AC8, 0x1670B8, 0xE3C8FF],
    },
];

// Top of the sky, horizon, glow, sun, far ridge, near ridge, mist.
const RIDGES: &[Set] = &[
    Set {
        palette: Palette::Blue,
        light: &[0x9CC3E8, 0xE9EEF2, 0xFFDDB0, 0xFFF9EC, 0x9FB9D3, 0x1E3F57, 0xEEF2F5],
        dark: &[0x070D26, 0x3B3C70, 0xE08A6E, 0xFFE2C4, 0x39457A, 0x04070F, 0x5A5C8C],
    },
    Set {
        palette: Palette::Rose,
        light: &[0xC9B9E4, 0xFBE3DC, 0xFFC59A, 0xFFF4E4, 0xC7A6C6, 0x47294A, 0xFBECEA],
        dark: &[0x120A26, 0x63315F, 0xF0915F, 0xFFE3BF, 0x54305F, 0x08040E, 0x7F4A72],
    },
    Set {
        palette: Palette::Green,
        light: &[0xA9D5D8, 0xF1F1DE, 0xFBE08E, 0xFFFBE8, 0x9CC2B4, 0x1C443B, 0xF0F4EC],
        dark: &[0x05141B, 0x25505A, 0xD9B263, 0xFFF0C4, 0x28545A, 0x020A0A, 0x47757A],
    },
];

// From shadow to light.
const SILK: &[Set] = &[
    Set {
        palette: Palette::Blue,
        light: &[0x7E9FD3, 0xA9C2E6, 0xCADAF1, 0xE3ECF8, 0xF6F8FB],
        dark: &[0x060B1A, 0x0E1A3B, 0x1B326F, 0x2F56A8, 0x6F97DD],
    },
    Set {
        palette: Palette::Rose,
        light: &[0xD08F9F, 0xE3B2B9, 0xF0D0D0, 0xF8E5E0, 0xFDF6F1],
        dark: &[0x12080F, 0x2C102A, 0x551C4F, 0x8A3868, 0xCB809C],
    },
    Set {
        palette: Palette::Graphite,
        light: &[0x8D949F, 0xB2B8C1, 0xD0D4DA, 0xE6E8EC, 0xF7F8F9],
        dark: &[0x08090B, 0x15171B, 0x2A2D34, 0x4A4F59, 0x8B929E],
    },
];

// Seven sheets, the front one first.
const PAPER: &[Set] = &[
    Set {
        palette: Palette::Rose,
        light: &[0xF4EEE6, 0xF3DACA, 0xF1C6B4, 0xE6A29B, 0xC97F8E, 0x93678F, 0x5E5182],
        dark: &[0x13151F, 0x1B1F33, 0x272B4C, 0x3A3766, 0x573E7B, 0x85518B, 0xC7718A],
    },
    Set {
        palette: Palette::Green,
        light: &[0xF1F2E9, 0xD6E4CA, 0xBAD6B8, 0x8DBEA0, 0x5C9C8C, 0x38787D, 0x275166],
        dark: &[0x0C1413, 0x12221F, 0x173330, 0x1D4A45, 0x28685D, 0x428D77, 0x8ABA9A],
    },
    Set {
        palette: Palette::Blue,
        light: &[0xF0F2F5, 0xD8E4F0, 0xB6CFE8, 0x8DB1DB, 0x668FC7, 0x4A6BA8, 0x374C82],
        dark: &[0x0E1119, 0x141B2D, 0x1B2A49, 0x264070, 0x375C9C, 0x5581C4, 0x8FB2E4],
    },
];

// Two for the ground, five ribbons.
const RIBBONS: &[Set] = &[
    Set {
        palette: Palette::Blue,
        light: &[0xE8EEF7, 0xF7EFEA, 0x7DB2F0, 0x8BDACF, 0xF3B5A3, 0xB5A4F0, 0xF0D189],
        dark: &[0x0A0E1B, 0x1B1430, 0x2E7CE0, 0x1EB2A1, 0xE0664E, 0x7B5BF0, 0xD8A139],
    },
    Set {
        palette: Palette::Green,
        light: &[0xEAF2EA, 0xF6F2E2, 0x7CC9A0, 0xC7DC86, 0x80C8D8, 0xF0CE8C, 0xA3B8EE],
        dark: &[0x08130F, 0x14202E, 0x22A06B, 0x8FB93A, 0x1F9DB8, 0xD69B35, 0x5B7DE8],
    },
];

// Top of the sky, middle, low, the glow behind the hill, the hill.
const NIGHT: &[Set] = &[
    Set {
        palette: Palette::Blue,
        light: &[0x9DBDE4, 0xC5D6EC, 0xEFE0D6, 0xF8CFA8, 0x5B6A86],
        dark: &[0x050916, 0x0B1838, 0x1C3B66, 0xC58C6C, 0x03050B],
    },
    Set {
        palette: Palette::Violet,
        light: &[0xB9B4E2, 0xD8CCEA, 0xF3DCDD, 0xF9CDB4, 0x6A5F83],
        dark: &[0x090714, 0x191237, 0x3A2059, 0xDF8A60, 0x050309],
    },
];

// Far water, the channel, the shallows, wet sand, dry sand, foam.
const SHALLOWS: &[Set] = &[
    Set {
        palette: Palette::Blue,
        light: &[0x8FCCD6, 0x56AABF, 0xC3E8E1, 0xD8C6AC, 0xF2E8D7, 0xFBFDFC],
        dark: &[0x061726, 0x0A2A44, 0x15526A, 0x2A303C, 0x3C3F4A, 0x8DA8BD],
    },
    Set {
        palette: Palette::Green,
        light: &[0xA3D6C4, 0x62B39D, 0xD0EDDD, 0xD6CBAC, 0xF1EBD8, 0xFBFDFB],
        dark: &[0x06191A, 0x0A3033, 0x16594F, 0x2B322F, 0x3D4540, 0x93B5A8],
    },
];

// The sheltered side in shade and where light reaches it, the side to the wind, its crest, haze, the light on the crest.
const SANDS: &[Set] = &[
    Set {
        palette: Palette::Sand,
        light: &[0xB9A58F, 0xD0BDA6, 0xE8D9C3, 0xF6ECDD, 0xEAEBEC, 0xFFF9EE],
        dark: &[0x0B0B10, 0x181922, 0x2D2E3D, 0x5A5566, 0x1B2031, 0xC7906C],
    },
    Set {
        palette: Palette::Rose,
        light: &[0xB99AA0, 0xD2B4B6, 0xEBD3CF, 0xF8E8E2, 0xECE7EC, 0xFFF4F0],
        dark: &[0x0F0A10, 0x1F1521, 0x3A2637, 0x6E4A5E, 0x211A2E, 0xE0917A],
    },
];
