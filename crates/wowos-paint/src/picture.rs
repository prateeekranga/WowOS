//! A picture that can be drawn in any rows, in any order, on any thread.

use crate::{designs, noise, Order};

/// The shape of a picture. Places are counted in units of its shorter side from its middle.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Frame {
    pub width: usize,
    /// The shorter side in pixels: one unit.
    pub unit: f32,
    pub half_wide: f32,
    pub half_high: f32,
}

impl Frame {
    /// How far down a place is, 0 at the top and 1 at the bottom.
    pub fn down(&self, v: f32) -> f32 {
        v / (2.0 * self.half_high) + 0.5
    }
}

/// A place in the picture.
#[derive(Clone, Copy, Debug)]
pub(crate) struct At {
    /// The column, for what is worked out once for each.
    pub x: usize,
    pub u: f32,
    pub v: f32,
    pub t: f32,
}

/// A design at work: what it draws at a place, as red, green and blue from 0 to 1, before the grain.
pub(crate) trait Scene: Send + Sync {
    fn pixel(&self, at: &At) -> [f32; 3];
}

/// Lays layers over each other as Windows does it: the first at the back, each giving its colour times how much it covers, and that. A
/// design that is made of layers (so that it can be taken apart and its layers moved) draws a place with this.
pub(crate) fn lay(layers: usize, mut layer: impl FnMut(usize) -> [f32; 4]) -> [f32; 3] {
    let mut colour = [0.0f32; 3];
    // What still shines through everything in front. From front to back, because most pixels are done after one or two.
    let mut open = 1.0f32;
    for index in (0..layers).rev() {
        let [r, g, b, cover] = layer(index);
        colour[0] += open * r;
        colour[1] += open * g;
        colour[2] += open * b;
        open *= 1.0 - cover;
        if open < 0.0005 {
            break;
        }
    }
    colour
}

/// What every pixel of an order shares, worked out once. It holds a few megabytes (up to 12 for a picture that is very long and thin), and
/// every row of it can be drawn on its own.
pub struct Picture {
    frame: Frame,
    height: u32,
    scene: Box<dyn Scene>,
    grain: u32,
}

impl Picture {
    /// Works out what the picture shares (a few milliseconds). A side of 0 is drawn as 1, and one beyond [`MAX_SIDE`](crate::MAX_SIDE) as
    /// that.
    pub fn new(order: &Order) -> Picture {
        let order = order.settled();
        let (w, h) = (order.width as f32, order.height as f32);
        let unit = w.min(h);
        let frame = Frame { width: order.width as usize, unit, half_wide: w / unit / 2.0, half_high: h / unit / 2.0 };
        Picture { scene: designs::scene(&frame, &order), frame, height: order.height, grain: noise::hash(order.seed as i32, 77, 0x9a7d_1123) }
    }

    /// The size it is drawn at.
    pub fn width(&self) -> u32 {
        self.frame.width as u32
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    /// Draws as many whole rows as fit into `out`, from row `first` on, and as many as the picture has: three bytes a pixel, blue first,
    /// as Windows' encoders take them. Gives the number of rows drawn. What the rows are depends on the order alone, not on how the
    /// picture is cut into pieces or who draws them.
    pub fn rows(&self, first: u32, out: &mut [u8]) -> u32 {
        let left = self.height.saturating_sub(first) as usize;
        let mut drawn = 0;
        for (row, line) in out.chunks_exact_mut(self.frame.width * 3).take(left).enumerate() {
            let y = first as usize + row;
            let v = (y as f32 + 0.5) / self.frame.unit - self.frame.half_high;
            let t = self.frame.down(v);
            for (x, pixel) in line.chunks_exact_mut(3).enumerate() {
                let at = At { x, u: (x as f32 + 0.5) / self.frame.unit - self.frame.half_wide, v, t };
                let colour = self.scene.pixel(&at);
                // Grain, the same in all three: without it 256 steps show as stripes in a soft gradient.
                let (a, b) = (noise::hash(x as i32, y as i32, self.grain), noise::hash(x as i32, y as i32, self.grain ^ 0x3c6e_f372));
                let half = |n: u32| (n & 0xffff) as f32 / 65536.0;
                let grain = half(a) + half(a >> 16) - 1.0 + 0.6 * (half(b) + half(b >> 16) - 1.0);
                for (byte, value) in pixel.iter_mut().zip([colour[2], colour[1], colour[0]]) {
                    debug_assert!(value.is_finite(), "a pixel that is not a number at {x}, {y}");
                    // A number that is not one (the cast makes it 0) must not reach the screen as anything but black.
                    *byte = (value * 255.0 + grain + 0.5).clamp(0.0, 255.0) as u8;
                }
            }
            drawn += 1;
        }
        drawn
    }
}
