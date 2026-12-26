//! Dock sizes. Mirrors `ui/src/lib/dock/metrics.ts`: the core needs the same numbers to size the dock window and reserve screen space.
//! `dock_metrics_cases.json` holds the examples, and the tests of both languages read it.

use crate::model::{DockSettings, DockShelf};

/// Room above the largest icon for the name that appears on hover, CSS pixels.
pub const LABEL_ZONE: u32 = 44;
/// The same beside the icons of a dock at the side of the display, where a name needs room for its length.
pub const LABEL_ZONE_BESIDE: u32 = 260;
pub const MAX_MAGNIFY: f64 = 2.2;
/// The free space on the inner side of the shelf, which is the side away from the edge of the display: windows are kept out of the strip
/// as far as this, so that the magnified icons never lie on what is under them. A shelf that reaches the edge has none.
pub const CLEAR: u32 = 6;

/// How many CSS pixels the dock window's depth is a multiple of. At 187.5 percent a window of 8 CSS pixels is 15 physical ones, so a depth
/// that is a multiple of 8 is a whole number of physical pixels at every scale that is a multiple of an eighth, which takes in every scale
/// in Windows' own list (100 to 500 percent, in steps of 25 or 50). A scale that a person typed, such as 110 percent, or a larger text size can
/// be one in between: there the depth is rounded to whole pixels (`layout`), and what stands at the far edge can be a part of a pixel outside.
pub const DEPTH_STEP: u32 = 8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DockGeometry {
    pub tile: u32,
    pub max_scale: f64,
    pub pad_top: u32,
    pub pad_bottom: u32,
    /// Space between the shelf and the edge of the display: `dock.edgeGap`, or none where the shelf reaches the edge.
    pub edge: u32,
    /// Free space on the other side of the shelf, [`CLEAR`], or none where the shelf reaches the edge.
    pub clear: u32,
    /// How thick the shelf is, measured from the edge of the display it is on. "Top" and "bottom" are meant that way
    /// too: a dock at the side has its bottom at the side.
    pub shelf_height: u32,
    /// How far the dock's window reaches into the display from that edge, CSS pixels: a multiple of [`DEPTH_STEP`], which is a whole number
    /// of physical pixels at every scale that is a multiple of an eighth. The web engine makes a page as large as the next whole CSS
    /// pixel, so in a window of any other size what stands at the far edge, as the dock does at the right or at the
    /// bottom, would be a little outside.
    pub window_depth: u32,
}

/// JavaScript's `Math.round`: halves go up.
fn round(v: f64) -> u32 {
    (v + 0.5).floor() as u32
}

/// The sizes of the dock for these settings. Only the shelf, the gap to the edge, the size, the magnification and the position count: every
/// other choice about how the dock looks is the page's own.
///
/// So is what becomes of a dock that is too long for its display: the page draws it with smaller icons than were chosen (`fittingSize`), also smaller than
/// the least that can be chosen. The window and the strip stay as deep as the chosen size asks, so no app's window moves when an icon comes or goes.
pub fn dock_geometry(dock: &DockSettings) -> DockGeometry {
    let tile = dock.size.clamp(24, 96);
    let max_scale = if dock.magnify && dock.magnify_scale.is_finite() { dock.magnify_scale.clamp(1.0, MAX_MAGNIFY) } else { 1.0 };
    let pad_top = round(tile as f64 * 0.125);
    let pad_bottom = round(tile as f64 * 0.19);
    let above = if dock.position.is_upright() { LABEL_ZONE_BESIDE } else { LABEL_ZONE };
    let (edge, clear) = if dock.shelf == DockShelf::Edge { (0, 0) } else { (dock.edge_gap.min(32), CLEAR) };
    DockGeometry {
        tile,
        max_scale,
        pad_top,
        pad_bottom,
        edge,
        clear,
        shelf_height: pad_top + tile + pad_bottom,
        window_depth: (edge + pad_bottom + (tile as f64 * max_scale).ceil() as u32 + above).next_multiple_of(DEPTH_STEP),
    }
}

impl DockGeometry {
    /// Screen space the dock keeps for itself at rest: the gap to the edge, the shelf, and the free space on its other side.
    pub fn reserved_depth(&self) -> u32 {
        self.edge + self.shelf_height + self.clear
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::DockPosition;
    use serde::Deserialize;

    /// One example of `dock_metrics_cases.json`, which `ui/src/lib/dock/metrics.test.ts` reads as well: the settings that count (the rest
    /// are the usual ones) and what the sums come to.
    #[derive(Deserialize)]
    struct Case {
        name: String,
        dock: DockSettings,
        expect: Expect,
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Expect {
        tile: u32,
        max_scale: f64,
        pad_top: u32,
        pad_bottom: u32,
        edge: u32,
        clear: u32,
        shelf_height: u32,
        window_depth: u32,
        reserved_depth: u32,
    }

    fn cases() -> Vec<Case> {
        serde_json::from_str(include_str!("dock_metrics_cases.json")).expect("dock_metrics_cases.json is a list of cases")
    }

    fn dock(size: u32, magnify: bool, scale: f64, position: DockPosition) -> DockSettings {
        DockSettings { size, magnify, magnify_scale: scale, position, ..DockSettings::default() }
    }

    #[test]
    fn every_case_of_the_table_comes_out_as_it_says() {
        let cases = cases();
        assert!(cases.len() >= 15, "the table was not read");
        for Case { name, dock, expect } in cases {
            let g = dock_geometry(&dock);
            let found = [g.tile, g.pad_top, g.pad_bottom, g.edge, g.clear, g.shelf_height, g.window_depth, g.reserved_depth()];
            let wanted = [
                expect.tile,
                expect.pad_top,
                expect.pad_bottom,
                expect.edge,
                expect.clear,
                expect.shelf_height,
                expect.window_depth,
                expect.reserved_depth,
            ];
            assert_eq!(found, wanted, "{name}");
            assert_eq!(g.max_scale, expect.max_scale, "{name}");
        }
    }

    #[test]
    fn the_usual_dock_is_what_it_always_was() {
        let g = dock_geometry(&DockSettings::default());
        assert_eq!((g.tile, g.pad_top, g.pad_bottom, g.edge, g.clear), (48, 6, 9, 6, 6));
        assert_eq!(g.shelf_height, 63);
        assert_eq!(g.window_depth, 144, "6 + 9 + 82 + 44 is 141, made a whole number of eighths");
        assert_eq!(g.reserved_depth(), 63 + 12);
        let beside = dock_geometry(&dock(48, true, 1.7, DockPosition::Left));
        assert_eq!(beside.window_depth, 360, "6 + 9 + 82 + 260 is 357");
        assert_eq!(DockGeometry { window_depth: g.window_depth, ..beside }, g);
    }

    #[test]
    fn the_shelf_at_the_edge_has_no_gap_on_either_side_and_the_others_count_the_gap_once() {
        let mut settings = DockSettings::default();
        settings.shelf = DockShelf::Edge;
        settings.edge_gap = 20;
        let at_the_edge = dock_geometry(&settings);
        assert_eq!((at_the_edge.edge, at_the_edge.clear, at_the_edge.reserved_depth()), (0, 0, at_the_edge.shelf_height));
        for shelf in [DockShelf::Free, DockShelf::Bare] {
            settings.shelf = shelf;
            let g = dock_geometry(&settings);
            assert_eq!((g.edge, g.clear, g.reserved_depth()), (20, CLEAR, 20 + g.shelf_height + CLEAR), "{shelf:?}");
        }
    }

    /// Every size, with and without magnification, in all three places, with every shelf and gap: the window is a whole number of
    /// physical pixels at every scale that is a multiple of an eighth up to 500 percent, 187.5 percent among them. At that scale a window of
    /// 148 CSS pixels is 277.5 physical ones, and what stands at the far edge of it is half a pixel outside.
    #[test]
    fn the_window_is_a_whole_number_of_pixels_at_every_eighth_of_a_scale() {
        let scales: Vec<f64> = (8..=40).map(|eighths| f64::from(eighths) / 8.0).collect();
        assert!(scales.contains(&1.875) && scales.contains(&1.25) && scales.contains(&5.0));
        for size in 24..=96 {
            for (magnify, position) in [(false, DockPosition::Bottom), (true, DockPosition::Bottom), (true, DockPosition::Left)] {
                for (shelf, gap) in [(DockShelf::Free, 0), (DockShelf::Free, 6), (DockShelf::Free, 10), (DockShelf::Free, 31), (DockShelf::Edge, 6)] {
                    let mut settings = dock(size, magnify, 1.7, position);
                    (settings.shelf, settings.edge_gap) = (shelf, gap);
                    let depth = dock_geometry(&settings).window_depth;
                    assert_eq!(depth % DEPTH_STEP, 0, "{size} {shelf:?} {gap}");
                    for scale in &scales {
                        assert_eq!((f64::from(depth) * scale).fract(), 0.0, "{size} {shelf:?} {gap} at {scale}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_window_always_holds_the_strip_that_is_kept_free() {
        for size in 24..=96 {
            for scale in [1.0, 1.7, 2.2] {
                for (shelf, gap) in [(DockShelf::Free, 0), (DockShelf::Free, 32), (DockShelf::Bare, 12), (DockShelf::Edge, 32)] {
                    for position in [DockPosition::Bottom, DockPosition::Right] {
                        let mut settings = dock(size, true, scale, position);
                        (settings.shelf, settings.edge_gap) = (shelf, gap);
                        let g = dock_geometry(&settings);
                        assert!(g.window_depth >= g.reserved_depth(), "{size} {scale} {shelf:?} {gap}: {g:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn settings_are_kept_inside_their_limits() {
        assert_eq!(dock_geometry(&dock(10, true, 9.0, DockPosition::Bottom)).tile, 24);
        assert_eq!(dock_geometry(&dock(500, true, 9.0, DockPosition::Bottom)).tile, 96);
        assert_eq!(dock_geometry(&dock(48, true, 9.0, DockPosition::Bottom)).max_scale, 2.2);
        assert_eq!(dock_geometry(&dock(48, true, 0.2, DockPosition::Bottom)).max_scale, 1.0);
        assert_eq!(dock_geometry(&dock(48, true, f64::NAN, DockPosition::Bottom)).max_scale, 1.0);
        let wide = DockSettings { edge_gap: u32::MAX, ..DockSettings::default() };
        assert_eq!(dock_geometry(&wide).edge, 32, "a gap that no setting can hold does not overflow the sums");
    }
}
