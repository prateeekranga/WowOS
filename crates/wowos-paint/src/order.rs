//! Which picture is wanted: the words the settings use, how large, and the number that names it.

/// The painter's own version. Raise it whenever a formula changes what any order draws: it is part of [`Order::key`], so pictures
/// that were kept under the old key are drawn again, and the tests that hold the pictures to numbers say so until their numbers are new.
pub const VERSION: u32 = 1;

/// The longest side drawn. Larger orders are drawn at this size and say so through [`Picture::width`](crate::Picture::width).
pub const MAX_SIDE: u32 = 8192;

/// What a design is called in the settings, and what the numbers of the key are. Never renumber: a kept file would change its name.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Design {
    Haze = 0,
    Ridges = 1,
    Silk = 2,
    Paper = 3,
    Ribbons = 4,
    Night = 5,
    Shallows = 6,
    Sands = 7,
}

/// A set of colours. Each design has some of them, in the order it shows them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Palette {
    Blue = 0,
    Green = 1,
    Rose = 2,
    Violet = 3,
    Graphite = 4,
    Sand = 5,
}

impl Design {
    pub const ALL: [Design; 8] = [
        Design::Haze,
        Design::Ridges,
        Design::Silk,
        Design::Paper,
        Design::Ribbons,
        Design::Night,
        Design::Shallows,
        Design::Sands,
    ];

    pub fn word(self) -> &'static str {
        match self {
            Design::Haze => "haze",
            Design::Ridges => "ridges",
            Design::Silk => "silk",
            Design::Paper => "paper",
            Design::Ribbons => "ribbons",
            Design::Night => "night",
            Design::Shallows => "shallows",
            Design::Sands => "sands",
        }
    }

    pub fn from_word(word: &str) -> Option<Design> {
        Design::ALL.into_iter().find(|d| d.word() == word)
    }

    /// The set that is drawn when `palette` is asked for: that one if the design has it, else the design's first.
    pub fn set(self, palette: Palette) -> Palette {
        crate::palettes::find(self, palette).palette
    }
}

impl Palette {
    pub const ALL: [Palette; 6] = [Palette::Blue, Palette::Green, Palette::Rose, Palette::Violet, Palette::Graphite, Palette::Sand];

    pub fn word(self) -> &'static str {
        match self {
            Palette::Blue => "blue",
            Palette::Green => "green",
            Palette::Rose => "rose",
            Palette::Violet => "violet",
            Palette::Graphite => "graphite",
            Palette::Sand => "sand",
        }
    }

    pub fn from_word(word: &str) -> Option<Palette> {
        Palette::ALL.into_iter().find(|p| p.word() == word)
    }
}

/// Which picture, and how large.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Order {
    pub design: Design,
    /// A set the design does not have is drawn as its first.
    pub palette: Palette,
    pub dark: bool,
    pub seed: u32,
    /// Degrees by which all colours are turned round the wheel. Whole turns make no difference.
    pub hue: i16,
    pub width: u32,
    pub height: u32,
}

impl Order {
    /// The same order with everything that makes no difference to the picture put in one form: the set that is really drawn, the hue
    /// between -180 and 179 degrees and the size between 1 and [`MAX_SIDE`].
    pub(crate) fn settled(&self) -> Order {
        Order {
            palette: self.design.set(self.palette),
            hue: ((i32::from(self.hue) + 180).rem_euclid(360) - 180) as i16,
            width: self.width.clamp(1, MAX_SIDE),
            height: self.height.clamp(1, MAX_SIDE),
            ..*self
        }
    }

    /// Which picture this is: a number that is the same on every computer and in every run, and that differs when anything that changes
    /// the picture differs, the painter's [`VERSION`] included. Orders that draw the very same picture (a set the design does not have,
    /// a hue a whole turn away, a side beyond [`MAX_SIDE`]) have the same key. It is meant to become a file name.
    pub fn key(&self) -> u64 {
        let order = self.settled();
        let mut hash = 0xcbf2_9ce4_8422_2325u64;
        let mut put = |bytes: &[u8]| {
            for &byte in bytes {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3);
            }
        };
        put(&VERSION.to_le_bytes());
        put(&[order.design as u8, order.palette as u8, u8::from(order.dark)]);
        put(&order.seed.to_le_bytes());
        put(&order.hue.to_le_bytes());
        put(&order.width.to_le_bytes());
        put(&order.height.to_le_bytes());
        // FNV leaves the last bytes' influence in the low bits; this spreads it over all of them.
        hash ^= hash >> 32;
        hash = hash.wrapping_mul(0x9e37_79b9_7f4a_7c15);
        hash ^ (hash >> 29)
    }
}
