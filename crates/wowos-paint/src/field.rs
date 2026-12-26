//! Smooth functions of the plane, worked out once on a coarse grid and read between its points. Everything in a design that changes
//! slowly is kept like this, so that a pixel costs a few readings and not a few hundred steps of arithmetic.
//!
//! A design that needs several such functions keeps them in one `Field`, with all of them stored point by point, and reads them together:
//! the cell of a place and the weights of the points around it are worked out once, and the sums for all functions run side by side.
//! Each function is summed in the order in which it would be alone, so each gives the very same number.

use crate::Frame;

/// Points to a unit, which is the shorter side of the picture.
const FINE: f32 = 96.0;

/// The most points a field may have. A picture of any ordinary shape stays below it (one that is 21:9 has about 24 000, a stretch of three
/// 32:9 displays about 106 000), so it is drawn exactly as the points to a unit say. One that is more than 28 times longer than it is
/// high would have tens of millions, and gets fewer points to a unit instead, which is still far more than it has pixels.
const MOST_POINTS: f32 = 262_144.0;

/// `N` functions of the plane on one grid.
pub struct Field<const N: usize> {
    /// Points to a unit.
    fine: f32,
    left: f32,
    top: f32,
    across: usize,
    down: usize,
    /// The `N` values of each point, point after point, row after row.
    values: Vec<[f32; N]>,
}

/// Where a place lies on a grid: the first of the 4 by 4 points around it, and their weights across and down.
#[derive(Clone, Copy)]
pub struct Cell {
    start: usize,
    across: [f32; 4],
    down: [f32; 4],
}

/// A [`Cell`] that also has the weights of the slope, for the reading of a value together with its slope.
#[derive(Clone, Copy)]
pub struct SlopeCell {
    cell: Cell,
    across: [f32; 4],
    down: [f32; 4],
}

/// The weights of a cubic B-spline for the four points around a place, and those of its slope.
fn weights(t: f32) -> ([f32; 4], [f32; 4]) {
    let (t2, t3) = (t * t, t * t * t);
    (
        [(1.0 - 3.0 * t + 3.0 * t2 - t3) / 6.0, (4.0 - 6.0 * t2 + 3.0 * t3) / 6.0, (1.0 + 3.0 * t + 3.0 * t2 - 3.0 * t3) / 6.0, t3 / 6.0],
        [(-1.0 + 2.0 * t - t2) / 2.0, (-4.0 * t + 3.0 * t2) / 2.0, (1.0 + 2.0 * t - 3.0 * t2) / 2.0, t2 / 2.0],
    )
}

impl<const N: usize> Field<N> {
    /// Works `f(u, v)` out for a picture and `margin` units around it.
    pub fn new(frame: &Frame, margin: f32, f: impl Fn(f32, f32) -> [f32; N]) -> Field<N> {
        let (wide, high) = ((frame.half_wide + margin) * 2.0, (frame.half_high + margin) * 2.0);
        // The most points to a unit for which (wide * fine + 7) * (high * fine + 7) does not pass MOST_POINTS: the larger root of a quadratic.
        let (a, b) = (wide * high, 7.0 * (wide + high));
        let fine = FINE.min((-b + (b * b + 4.0 * a * (MOST_POINTS - 49.0)).sqrt()) / (2.0 * a));
        let left = -frame.half_wide - margin - 2.0 / fine;
        let top = -frame.half_high - margin - 2.0 / fine;
        let across = (wide * fine) as usize + 7;
        let down = (high * fine) as usize + 7;
        let mut values = Vec::with_capacity(across * down);
        for j in 0..down {
            for i in 0..across {
                values.push(f(left + i as f32 / fine, top + j as f32 / fine));
            }
        }
        Field { fine, left, top, across, down, values }
    }

    /// Which point and which part of the way to the next one a place is at. Beyond the grid it is the nearest place that is on it.
    fn place(&self, u: f32, v: f32) -> (usize, usize, f32, f32) {
        let x = ((u - self.left) * self.fine).clamp(1.0, self.across as f32 - 3.001);
        let y = ((v - self.top) * self.fine).clamp(1.0, self.down as f32 - 3.001);
        let (i, j) = (x as usize, y as usize);
        (i, j, x - i as f32, y - j as f32)
    }

    pub fn cell(&self, u: f32, v: f32) -> Cell {
        let (i, j, fx, fy) = self.place(u, v);
        Cell { start: (j - 1) * self.across + i - 1, across: weights(fx).0, down: weights(fy).0 }
    }

    pub fn slope_cell(&self, u: f32, v: f32) -> SlopeCell {
        let (i, j, fx, fy) = self.place(u, v);
        let ((wx, sx), (wy, sy)) = (weights(fx), weights(fy));
        SlopeCell { cell: Cell { start: (j - 1) * self.across + i - 1, across: wx, down: wy }, across: sx, down: sy }
    }

    /// The four points of row `k` of the cell.
    fn row(&self, cell: &Cell, k: usize) -> &[[f32; N]] {
        &self.values[cell.start + k * self.across..][..4]
    }

    /// All the functions at the place of the cell.
    pub fn at(&self, cell: &Cell) -> [f32; N] {
        let mut sum = [0.0f32; N];
        for k in 0..4 {
            let (row, wx) = (self.row(cell, k), cell.across);
            for f in 0..N {
                sum[f] += cell.down[k] * (wx[0] * row[0][f] + wx[1] * row[1][f] + wx[2] * row[2][f] + wx[3] * row[3][f]);
            }
        }
        sum
    }

    /// For each function its value and its slope across and down, per unit.
    pub fn slopes(&self, cell: &SlopeCell) -> [[f32; 3]; N] {
        let (mut value, mut across, mut down) = ([0.0f32; N], [0.0f32; N], [0.0f32; N]);
        for k in 0..4 {
            let (row, wx, sx) = (self.row(&cell.cell, k), cell.cell.across, cell.across);
            for f in 0..N {
                let along = wx[0] * row[0][f] + wx[1] * row[1][f] + wx[2] * row[2][f] + wx[3] * row[3][f];
                value[f] += cell.cell.down[k] * along;
                down[f] += cell.down[k] * along;
                across[f] += cell.cell.down[k] * (sx[0] * row[0][f] + sx[1] * row[1][f] + sx[2] * row[2][f] + sx[3] * row[3][f]);
            }
        }
        std::array::from_fn(|f| [value[f], across[f] * self.fine, down[f] * self.fine])
    }
}

impl Field<1> {
    pub fn value(&self, u: f32, v: f32) -> f32 {
        self.at(&self.cell(u, v))[0]
    }

    /// The value and its slope across and down, per unit.
    pub fn slope(&self, u: f32, v: f32) -> [f32; 3] {
        self.slopes(&self.slope_cell(u, v))[0]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(width: f32, height: f32) -> Frame {
        let unit = width.min(height);
        Frame { width: width as usize, unit, half_wide: width / unit / 2.0, half_high: height / unit / 2.0 }
    }

    #[test]
    fn a_function_that_is_a_plane_is_read_back_with_its_slope() {
        let field = Field::new(&frame(320.0, 200.0), 0.0, |u, v| [3.0 * u - 2.0 * v + 1.0]);
        for (u, v) in [(0.0, 0.0), (0.4, -0.3), (-0.7, 0.45), (0.77, 0.49)] {
            let [value, across, down] = field.slope(u, v);
            assert!((value - (3.0 * u - 2.0 * v + 1.0)).abs() < 1e-3, "value at {u}, {v}: {value}");
            assert!((across - 3.0).abs() < 1e-2 && (down + 2.0).abs() < 1e-2, "slope at {u}, {v}: {across}, {down}");
            assert!((field.value(u, v) - value).abs() < 1e-6);
        }
    }

    #[test]
    fn the_functions_of_a_field_are_read_apart_and_together_alike() {
        let field = Field::new(&frame(400.0, 250.0), 0.05, |u, v| [u * v, u + 2.0 * v, (u * 5.0).sin() * (v * 3.0).cos()]);
        let alone = Field::new(&frame(400.0, 250.0), 0.05, |u, v| [(u * 5.0).sin() * (v * 3.0).cos()]);
        for (u, v) in [(0.1, 0.2), (-0.6, 0.3), (0.8, -0.5), (9.0, 9.0), (-9.0, -9.0)] {
            let together = field.slopes(&field.slope_cell(u, v));
            assert_eq!(together[2], alone.slope(u, v), "the same number whether it is read alone or with others at {u}, {v}");
            assert_eq!(field.at(&field.cell(u, v))[2], alone.value(u, v));
            assert_eq!(together[0][0], field.at(&field.cell(u, v))[0], "reading the slope too does not change the value");
        }
    }

    #[test]
    fn an_ordinary_picture_has_all_its_points_and_an_extreme_one_has_a_bounded_number() {
        let ordinary = Field::new(&frame(2560.0, 1080.0), 0.0, |_, _| [0.0]);
        assert_eq!(ordinary.fine, FINE);
        assert!(ordinary.values.len() < 30_000);
        let triple = Field::new(&frame(11_520.0, 1080.0), 0.0, |_, _| [0.0]);
        assert_eq!(triple.fine, FINE, "three 32:9 displays side by side are drawn in full");
        for (w, h) in [(1.0, 8192.0), (8192.0, 1.0), (8192.0, 16.0), (3.0, 8192.0)] {
            let field = Field::new(&frame(w, h), 0.05, |_, _| [0.0]);
            assert!(field.values.len() < 300_000, "{w} by {h} has {} points", field.values.len());
            assert!(field.fine >= 1.0, "{w} by {h}: still more than one point to a unit");
            // Beyond its grid a field is read as at the edge of it, and never outside.
            let _ = field.slope(1e9, -1e9);
        }
    }
}
