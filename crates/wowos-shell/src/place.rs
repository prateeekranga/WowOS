//! Where a panel goes, given what opened it. Mirrors `ui/src/lib/panel-place.ts`, which the
//! browser preview uses; the tests pin the same examples on both sides.

/// Space between the opener and the panel: below a title in the menu bar, and above or beside an icon in the dock.
pub const GAP_BELOW: f64 = 5.0;
pub const GAP_ABOVE: f64 = 12.0;
/// Panels keep at least this far from the edge of the display.
pub const EDGE: f64 = 6.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Below,
    Above,
    Left,
    Right,
}

/// Which edges line up, those at the start being the left ones, or the upper ones of a panel beside its opener.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Start,
    Center,
    End,
}

/// A rectangle in whatever unit the caller works in; all arguments must share it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Box2 {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// `unit` is how many of the caller's units make one CSS pixel (the display scale when working in
/// physical pixels), so the gaps come out the same size on every display.
pub fn place_panel(opener: Box2, side: Side, align: Align, width: f64, height: f64, bounds: Box2, unit: f64) -> Box2 {
    let aligned = |start: f64, length: f64, size: f64| match align {
        Align::Start => start,
        Align::End => start + length - size,
        Align::Center => start + length / 2.0 - size / 2.0,
    };
    let mut x = match side {
        Side::Below | Side::Above => aligned(opener.x, opener.width, width),
        Side::Left => opener.x - GAP_ABOVE * unit - width,
        Side::Right => opener.x + opener.width + GAP_ABOVE * unit,
    };
    let mut y = match side {
        Side::Below => opener.y + opener.height + GAP_BELOW * unit,
        Side::Above => opener.y - GAP_ABOVE * unit - height,
        Side::Left | Side::Right => aligned(opener.y, opener.height, height),
    };
    let edge = EDGE * unit;
    x = x.min(bounds.x + bounds.width - edge - width).max(bounds.x + edge);
    y = y.min(bounds.y + bounds.height - edge - height).max(bounds.y + edge);
    // JavaScript's Math.round, so both sides agree on halves.
    Box2 { x: (x + 0.5).floor(), y: (y + 0.5).floor(), width, height }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BOUNDS: Box2 = Box2 { x: 0.0, y: 0.0, width: 1000.0, height: 600.0 };

    fn opener(x: f64, y: f64, width: f64, height: f64) -> Box2 {
        Box2 { x, y, width, height }
    }

    #[test]
    fn menu_hangs_below_its_title() {
        let r = place_panel(opener(100.0, 2.0, 60.0, 24.0), Side::Below, Align::Start, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!((r.x, r.y), (100.0, 26.0 + GAP_BELOW));
    }

    #[test]
    fn status_items_line_up_right_edges() {
        let r = place_panel(opener(900.0, 2.0, 40.0, 24.0), Side::Below, Align::End, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!(r.x + r.width, 940.0);
    }

    #[test]
    fn dock_menu_is_centred_above_its_icon() {
        let r = place_panel(opener(480.0, 520.0, 48.0, 48.0), Side::Above, Align::Center, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!(r.x + r.width / 2.0, 504.0);
        assert_eq!(r.y + r.height, 520.0 - GAP_ABOVE);
    }

    #[test]
    fn a_menu_of_a_dock_at_the_side_is_beside_its_icon() {
        let icon = |x: f64, y: f64| opener(x, y, 48.0, 48.0);
        let r = place_panel(icon(12.0, 280.0), Side::Right, Align::Center, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!((r.x, r.y + r.height / 2.0), (60.0 + GAP_ABOVE, 304.0));
        let r = place_panel(icon(940.0, 280.0), Side::Left, Align::Center, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!((r.x + r.width, r.y + r.height / 2.0), (940.0 - GAP_ABOVE, 304.0));
        // One near an end of the dock is as near to its icon as the display allows.
        let r = place_panel(icon(12.0, 540.0), Side::Right, Align::Center, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!(r.y + r.height, 600.0 - EDGE);
        let r = place_panel(icon(12.0, 100.0), Side::Right, Align::Start, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!(r.y, 100.0);
        let r = place_panel(icon(12.0, 400.0), Side::Right, Align::End, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!(r.y + r.height, 448.0);
    }

    #[test]
    fn stays_on_the_display() {
        let right = place_panel(opener(950.0, 2.0, 40.0, 24.0), Side::Below, Align::Start, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!(right.x + right.width, 1000.0 - EDGE);
        let left = place_panel(opener(10.0, 520.0, 48.0, 48.0), Side::Above, Align::Center, 200.0, 300.0, BOUNDS, 1.0);
        assert_eq!(left.x, EDGE);
    }

    #[test]
    fn respects_bounds_away_from_the_origin() {
        let second = Box2 { x: 1000.0, y: -200.0, width: 800.0, height: 600.0 };
        let r = place_panel(opener(1001.0, -198.0, 30.0, 24.0), Side::Below, Align::End, 200.0, 300.0, second, 1.0);
        assert_eq!((r.x, r.y), (1000.0 + EDGE, -174.0 + GAP_BELOW));
    }

    #[test]
    fn gaps_scale_with_the_display() {
        let r = place_panel(opener(100.0, 0.0, 60.0, 35.0), Side::Below, Align::Start, 250.0, 300.0, BOUNDS, 1.25);
        assert_eq!(r.y, (35.0f64 + GAP_BELOW * 1.25 + 0.5).floor());
    }
}
