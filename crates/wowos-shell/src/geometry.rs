//! Rectangles in physical pixels.

use serde::{Deserialize, Serialize};
use windows::Win32::Foundation::RECT;

/// A rectangle in physical pixels on the virtual screen. `right` and `bottom` are exclusive.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct PxRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl PxRect {
    pub const fn new(left: i32, top: i32, right: i32, bottom: i32) -> Self {
        Self { left, top, right, bottom }
    }

    pub const fn from_size(left: i32, top: i32, width: i32, height: i32) -> Self {
        Self { left, top, right: left + width, bottom: top + height }
    }

    pub const fn width(&self) -> i32 {
        self.right - self.left
    }

    pub const fn height(&self) -> i32 {
        self.bottom - self.top
    }

    pub const fn is_empty(&self) -> bool {
        self.right <= self.left || self.bottom <= self.top
    }

    pub const fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.left && x < self.right && y >= self.top && y < self.bottom
    }

    /// True when `other` lies inside this rectangle, allowing `slack` pixels on every side.
    pub const fn covers(&self, other: &PxRect, slack: i32) -> bool {
        other.left >= self.left - slack
            && other.top >= self.top - slack
            && other.right <= self.right + slack
            && other.bottom <= self.bottom + slack
    }

    pub fn intersects(&self, other: &PxRect) -> bool {
        self.left < other.right && other.left < self.right && self.top < other.bottom && other.top < self.bottom
    }

    /// How many pixels two rectangles have in common.
    pub fn shared_area(&self, other: &PxRect) -> i64 {
        let width = i64::from(self.right.min(other.right)) - i64::from(self.left.max(other.left));
        let height = i64::from(self.bottom.min(other.bottom)) - i64::from(self.top.max(other.top));
        width.max(0) * height.max(0)
    }

    /// The part that two rectangles have in common, which is empty when they do not touch.
    pub fn common(&self, other: &PxRect) -> PxRect {
        PxRect::new(self.left.max(other.left), self.top.max(other.top), self.right.min(other.right), self.bottom.min(other.bottom))
    }

    pub const fn inflate(&self, by: i32) -> Self {
        Self { left: self.left - by, top: self.top - by, right: self.right + by, bottom: self.bottom + by }
    }

    pub const fn offset(&self, dx: i32, dy: i32) -> Self {
        Self { left: self.left + dx, top: self.top + dy, right: self.right + dx, bottom: self.bottom + dy }
    }
}

impl From<RECT> for PxRect {
    fn from(r: RECT) -> Self {
        Self { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

impl From<PxRect> for RECT {
    fn from(r: PxRect) -> Self {
        RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn size_and_emptiness() {
        let r = PxRect::from_size(10, 20, 300, 40);
        assert_eq!((r.width(), r.height()), (300, 40));
        assert!(!r.is_empty());
        assert!(PxRect::new(5, 5, 5, 9).is_empty());
    }

    #[test]
    fn contains_excludes_far_edges() {
        let r = PxRect::new(0, 0, 10, 10);
        assert!(r.contains(0, 0));
        assert!(r.contains(9, 9));
        assert!(!r.contains(10, 9));
        assert!(!r.contains(9, 10));
    }

    #[test]
    fn covers_with_slack() {
        let monitor = PxRect::new(0, 0, 1920, 1200);
        assert!(monitor.covers(&PxRect::new(0, 0, 1920, 1200), 0));
        assert!(monitor.covers(&PxRect::new(-1, -1, 1921, 1201), 1));
        assert!(!monitor.covers(&PxRect::new(-8, -8, 1928, 1208), 1));
    }

    #[test]
    fn intersects_needs_overlap_not_touch() {
        let a = PxRect::new(0, 0, 10, 10);
        assert!(a.intersects(&PxRect::new(9, 9, 20, 20)));
        assert!(!a.intersects(&PxRect::new(10, 0, 20, 10)));
    }

    #[test]
    fn what_two_rectangles_have_in_common() {
        let a = PxRect::new(0, 0, 10, 10);
        assert_eq!(a.common(&PxRect::new(8, 7, 20, 20)), PxRect::new(8, 7, 10, 10));
        assert_eq!(a.common(&PxRect::new(2, 2, 4, 4)), PxRect::new(2, 2, 4, 4));
        assert!(a.common(&PxRect::new(10, 0, 20, 10)).is_empty() && a.common(&PxRect::new(15, 15, 20, 20)).is_empty());
    }

    #[test]
    fn what_two_rectangles_share_is_counted_in_pixels() {
        let a = PxRect::new(0, 0, 10, 10);
        assert_eq!(a.shared_area(&PxRect::new(8, 7, 20, 20)), 6);
        assert_eq!(a.shared_area(&PxRect::new(2, 2, 4, 4)), 4);
        assert_eq!(a.shared_area(&PxRect::new(10, 0, 20, 10)), 0);
        // Apart in both directions: two negative lengths must not make a positive area.
        assert_eq!(a.shared_area(&PxRect::new(15, 15, 20, 20)), 0);
        let everything = PxRect::new(i32::MIN, i32::MIN, i32::MAX, i32::MAX);
        assert_eq!(everything.shared_area(&a), 100);
        assert!(PxRect::new(-32768, -32768, 32767, 32767).shared_area(&everything) > 0, "the largest there is does not overflow");
    }
}
