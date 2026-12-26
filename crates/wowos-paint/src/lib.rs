//! Draws WowOS's own wallpapers. Arithmetic only: no Windows, no files, no dependencies.
//!
//! An [`Order`] says which picture and how large; [`Order::key`] names it. [`Picture::new`] works out what the whole picture shares, and
//! [`Picture::rows`] draws any rows of it, so that several threads can draw one picture and nobody has to hold all of it:
//! [`Picture::paint`] does that and hands the strips over in order. [`designs`] says what there is to choose from.
//!
//! Places are counted in units of the shorter side from the middle of the picture: a design looks the same at every size, and a wider
//! display sees more around the same middle.

mod colour;
mod designs;
mod field;
mod maths;
mod noise;
mod order;
mod palettes;
mod picture;
mod strips;

pub use order::{Design, MAX_SIDE, Order, Palette, VERSION};
pub use palettes::{DesignInfo, PaletteInfo, designs};
pub use picture::Picture;
pub use strips::{Painted, Strip};

pub(crate) use picture::{At, Frame, Scene, lay};
