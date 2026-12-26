//! Where each surface sits on a display, in physical pixels.

use crate::appbar::{Side, strip};
use crate::dock_metrics::dock_geometry;
use crate::geometry::PxRect;
use crate::model::{DockPosition, SearchLook, SearchPlace, SearchSettings, SearchSize, Settings};

/// A CSS length in physical pixels at a display scale, rounded the way the browser lays out.
pub fn px(css: f64, scale: f64) -> i32 {
    (css * scale).round() as i32
}

/// A length that came from a page, made safe to turn into pixels and to add to a position: a value
/// that is not a number (NaN, either infinity) is 0, and any other is held between `-limit` and
/// `limit`. `px` already saturates when it casts, but the sums after it are plain `i32` and would
/// overflow on the extremes. Never panics, whatever `limit` is: a negative one counts as its
/// magnitude and one that is not a number as 0.
pub fn css_len(value: f64, limit: f64) -> f64 {
    let limit = if limit.is_nan() { 0.0 } else { limit.abs() };
    if value.is_finite() { value.clamp(-limit, limit) } else { 0.0 }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Layout {
    /// The menu bar's window.
    pub bar: PxRect,
    /// The edge of the display that the dock is on.
    pub position: DockPosition,
    /// The dock's window: along the whole of that edge, and reaching far enough into the display for magnified
    /// icons and their labels. Most of it is empty and lets the pointer through.
    pub dock: PxRect,
    /// The strip along that edge that the dock keeps other windows out of.
    pub dock_reserved: PxRect,
    /// The part of the display that the dock has the use of, for itself and for what opens from it.
    pub room: PxRect,
}

/// `bounds` is the whole display, and `free` the part of it that the dock may use: all of it once the taskbar is out
/// of the way, and what is above the taskbar while that is still there. `has_bar`: this display has a menu bar, and
/// the dock's part begins below it.
pub fn layout(bounds: PxRect, free: PxRect, has_bar: bool, scale: f64, settings: &Settings) -> Layout {
    let bar = PxRect { bottom: bounds.top + px(f64::from(settings.bar.height), scale), ..bounds };
    let position = settings.dock.position;
    let top = if has_bar { free.top.max(bar.bottom) } else { free.top };
    // A dock at the bottom is in the middle of the display, whatever stands at the sides of it.
    let sides = if position.is_upright() { free } else { bounds };
    let room = PxRect { left: sides.left, top, right: sides.right, bottom: free.bottom.max(top + 1) };
    let geometry = dock_geometry(&settings.dock);
    let most = if position.is_upright() { room.width() } else { room.height() };
    let depth = |css: u32| px(f64::from(css), scale).min(most).max(1);
    let along = |depth: i32| strip(room, Side::from(position), depth);
    let (dock, dock_reserved) = (along(depth(geometry.window_depth)), along(depth(geometry.reserved_depth())));
    Layout { bar, position, dock, dock_reserved, room }
}

/// Room around Search's box for its shadow, CSS pixels. The page uses the same number.
pub const SEARCH_PAD: f64 = 28.0;
/// How far under the menu bar the box sits where it is asked to, CSS pixels.
const SEARCH_UNDER_BAR: f64 = 12.0;
/// How far down the display the box begins in the two places that are a share of its height.
const SEARCH_HIGH: f64 = 0.19;
const SEARCH_MIDDLE: f64 = 0.36;
/// What the preview beside the list adds to the width of the box, CSS pixels.
const SEARCH_PREVIEW: f64 = 300.0;
/// Room under the last row of the list, CSS pixels.
const SEARCH_FOOT: f64 = 24.0;

/// Search's window on one display and the box in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SearchBox {
    /// The window, physical pixels on the virtual screen: the box and the room around it for its shadow, cut to the display. Its list is as
    /// long as there is room for.
    pub window: PxRect,
    /// The box that the settings ask for, CSS pixels, before a display that is too small cuts it.
    pub width: f64,
    pub height: f64,
    /// How far from the top of the display the box begins, physical pixels.
    pub top: i32,
}

/// Search's box and window on the display `bounds` that is at `scale`, for what the settings ask of its size, place and look. `bar_bottom` is
/// where the menu bar on that display ends, in physical pixels on the virtual screen; a display without a bar has none, and is as if its bar
/// had no height. `search_box_cases.json` holds the examples, which `ui/src/lib/search/box.ts` is held to as well.
pub fn search_box(bounds: PxRect, scale: f64, bar_bottom: Option<i32>, search: &SearchSettings) -> SearchBox {
    let (width, field, row) = match search.size {
        SearchSize::Small => (560.0, 48.0, 38.0),
        SearchSize::Usual => (680.0, 56.0, 44.0),
        SearchSize::Large => (820.0, 64.0, 50.0),
    };
    let width = width + if search.look == SearchLook::Preview { SEARCH_PREVIEW } else { 0.0 };
    let height = field + f64::from(search.rows.clamp(6, 12)) * row + SEARCH_FOOT;
    let share = |share: f64| bounds.top + (f64::from(bounds.height()) * share).round() as i32;
    let wanted = match search.place {
        SearchPlace::Bar => bar_bottom.unwrap_or(bounds.top) + px(SEARCH_UNDER_BAR, scale),
        SearchPlace::High => share(SEARCH_HIGH),
        SearchPlace::Middle => share(SEARCH_MIDDLE),
    };
    // The window does not begin above the display, where the one above may be: on a display without a bar the box is not as near its top.
    let top = (wanted - px(SEARCH_PAD, scale)).max(bounds.top);
    // Not beyond the display, where the next one may be. The page's list is as long as there is room for.
    let window_width = px(width + SEARCH_PAD * 2.0, scale).min(bounds.width());
    let window_height = px(height + SEARCH_PAD * 2.0, scale).min(bounds.bottom - top);
    SearchBox {
        window: PxRect::from_size(bounds.left + (bounds.width() - window_width) / 2, top, window_width, window_height),
        width,
        height,
        top: top + px(SEARCH_PAD, scale) - bounds.top,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surfaces_hug_the_top_and_bottom_edges() {
        let bounds = PxRect::new(0, 0, 1920, 1200);
        let l = layout(bounds, bounds, true, 1.25, &Settings::default());
        assert_eq!(l.bar, PxRect::new(0, 0, 1920, 35));
        // The default dock window is 144 CSS pixels tall.
        assert_eq!(l.dock, PxRect::new(0, 1200 - 180, 1920, 1200));
        assert_eq!(l.dock_reserved.bottom, 1200);
        assert!(l.dock_reserved.height() < l.dock.height());
    }

    #[test]
    fn the_dock_sits_on_the_taskbar_while_it_is_still_there() {
        let bounds = PxRect::new(0, 0, 1920, 1200);
        let l = layout(bounds, PxRect { bottom: 1140, ..bounds }, true, 1.25, &Settings::default());
        assert_eq!((l.dock.top, l.dock.bottom), (1140 - 180, 1140));
        assert_eq!(l.room, PxRect::new(0, 35, 1920, 1140));
        // Another program's bar at the side does not move it out of the middle.
        let l = layout(bounds, PxRect::new(300, 0, 1920, 1140), false, 1.25, &Settings::default());
        assert_eq!((l.dock.left, l.dock.right, l.room.top), (0, 1920, 0));
    }

    #[test]
    fn a_dock_at_the_side_is_between_the_menu_bar_and_the_taskbar() {
        let bounds = PxRect::new(0, 0, 1920, 1200);
        let above_the_taskbar = PxRect { bottom: 1140, ..bounds };
        let mut settings = Settings::default();
        settings.dock.position = DockPosition::Left;
        // The window is 360 CSS pixels wide, and the strip 75.
        let l = layout(bounds, above_the_taskbar, true, 1.25, &settings);
        assert_eq!((l.dock, l.dock_reserved), (PxRect::new(0, 35, 450, 1140), PxRect::new(0, 35, 94, 1140)));
        assert_eq!(l.room, PxRect::new(0, 35, 1920, 1140));
        assert_eq!(l.bar, PxRect::new(0, 0, 1920, 35), "the bar is as wide as ever");
        settings.dock.position = DockPosition::Right;
        let l = layout(bounds, bounds, true, 1.25, &settings);
        assert_eq!((l.dock, l.dock_reserved), (PxRect::new(1920 - 450, 35, 1920, 1200), PxRect::new(1920 - 94, 35, 1920, 1200)));
        // A display without a menu bar: all of its side.
        assert_eq!(layout(bounds, bounds, false, 1.25, &settings).dock.top, 0);
        // Another program's bar has the outermost 60 pixels.
        let beside = PxRect { right: 1860, ..bounds };
        assert_eq!(layout(bounds, beside, true, 1.25, &settings).dock_reserved, PxRect::new(1860 - 94, 35, 1860, 1200));
    }

    #[test]
    fn a_display_with_hardly_any_room_still_has_a_dock() {
        let bounds = PxRect::new(0, 0, 200, 60);
        for position in [DockPosition::Bottom, DockPosition::Left, DockPosition::Right] {
            let mut settings = Settings::default();
            settings.dock.position = position;
            for free in [bounds, PxRect { bottom: 20, ..bounds }, PxRect { bottom: -500, ..bounds }] {
                let l = layout(bounds, free, true, 2.0, &settings);
                assert!(!l.dock.is_empty() && !l.dock_reserved.is_empty(), "{position:?} {free:?}: {l:?}");
                assert!(l.dock.covers(&l.dock_reserved, 0));
            }
        }
    }

    /// One example of `search_box_cases.json`: the display, what the settings ask of Search, and what comes of it.
    #[derive(serde::Deserialize)]
    struct SearchCase {
        name: String,
        display: SearchDisplay,
        search: SearchSettings,
        expect: SearchExpect,
    }

    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct SearchDisplay {
        bounds: [i32; 4],
        scale: f64,
        bar_bottom: Option<i32>,
    }

    #[derive(serde::Deserialize)]
    struct SearchExpect {
        window: PxRect,
        r#box: SearchBoxCss,
    }

    #[derive(serde::Deserialize)]
    struct SearchBoxCss {
        width: f64,
        height: f64,
        top: i32,
    }

    fn search_cases() -> Vec<SearchCase> {
        serde_json::from_str(include_str!("search_box_cases.json")).expect("search_box_cases.json is a list of cases")
    }

    #[test]
    fn every_case_of_the_table_of_search_boxes_comes_out_as_it_says() {
        let cases = search_cases();
        assert!(cases.len() >= 20, "the table was not read");
        for SearchCase { name, display: SearchDisplay { bounds: [left, top, right, bottom], scale, bar_bottom }, search, expect } in cases {
            let found = search_box(PxRect::new(left, top, right, bottom), scale, bar_bottom, &search);
            assert_eq!(found.window, expect.window, "{name}");
            assert_eq!((found.width, found.height, found.top), (expect.r#box.width, expect.r#box.height, expect.r#box.top), "{name}");
        }
    }

    #[test]
    fn the_usual_search_is_the_window_it_always_was() {
        // 680 by 520 and the room for the shadow, a fifth of the way down: what the overlays had in numbers of their own before.
        let displays = [(1.25, PxRect::new(0, 0, 1920, 1200)), (2.0, PxRect::new(1920, 0, 3286, 768)), (1.0, PxRect::new(-1080, -300, 0, 1620))];
        for (scale, bounds) in displays {
            let found = search_box(bounds, scale, Some(bounds.top + 28), &SearchSettings::default());
            let top = bounds.top + (f64::from(bounds.height()) * 0.19).round() as i32 - px(28.0, scale);
            let width = px(736.0, scale).min(bounds.width());
            let expected = PxRect::from_size(bounds.left + (bounds.width() - width) / 2, top, width, px(576.0, scale).min(bounds.bottom - top));
            assert_eq!(found.window, expected, "at {scale} on {bounds:?}");
        }
    }

    #[test]
    fn whatever_is_asked_of_search_its_window_stays_on_its_display_and_the_field_is_in_view() {
        let displays = [
            PxRect::new(0, 0, 1366, 768),
            PxRect::new(-1366, 0, 0, 768),
            PxRect::new(1920, -200, 1920 + 2560, 1240),
            PxRect::new(-1080, -300, 0, 1620),
        ];
        for bounds in displays {
            for scale in [1.0, 1.25, 1.75, 2.0] {
                for (size, look, place, rows) in [
                    (SearchSize::Small, SearchLook::List, SearchPlace::Bar, 6),
                    (SearchSize::Usual, SearchLook::List, SearchPlace::High, 10),
                    (SearchSize::Large, SearchLook::Preview, SearchPlace::Middle, 12),
                    (SearchSize::Large, SearchLook::Preview, SearchPlace::Bar, 12),
                    (SearchSize::Small, SearchLook::Preview, SearchPlace::Middle, 6),
                ] {
                    for bar in [None, Some(bounds.top + px(28.0, scale))] {
                        let search = SearchSettings { size, look, place, rows, ..SearchSettings::default() };
                        let found = search_box(bounds, scale, bar, &search);
                        let what = format!("{search:?} on {bounds:?} at {scale} with a bar of {bar:?}: {found:?}");
                        assert!(bounds.covers(&found.window, 0), "{what}");
                        // The field is in view: the box begins in the window, and the field fits under it.
                        let field = px(64.0, scale);
                        assert!(found.top >= 0 && found.window.top + px(28.0, scale) - bounds.top == found.top, "{what}");
                        assert!(found.window.bottom - (bounds.top + found.top) >= field, "{what}");
                    }
                }
            }
        }
    }

    #[test]
    fn a_larger_box_is_larger_in_every_way_it_is_asked_to_be() {
        let bounds = PxRect::new(0, 0, 3840, 2160);
        let box_of = |search: SearchSettings| search_box(bounds, 1.0, Some(28), &search).window;
        let usual = box_of(SearchSettings::default());
        let wider = box_of(SearchSettings { size: SearchSize::Large, ..SearchSettings::default() });
        let previewing = box_of(SearchSettings { look: SearchLook::Preview, ..SearchSettings::default() });
        let narrower = box_of(SearchSettings { size: SearchSize::Small, ..SearchSettings::default() });
        let longer = box_of(SearchSettings { rows: 12, ..SearchSettings::default() });
        assert_eq!((usual.width(), wider.width(), narrower.width(), previewing.width()), (736, 876, 616, 1036));
        assert_eq!((usual.height(), longer.height()), (576, 664));
        assert!(wider.height() > usual.height() && narrower.height() < usual.height(), "the rows are higher in a larger box");
        // Under the bar the box does not move with the height of the display; the other two places do.
        let at = |place| search_box(bounds, 1.0, Some(28), &SearchSettings { place, ..SearchSettings::default() }).top;
        assert_eq!((at(SearchPlace::Bar), at(SearchPlace::High), at(SearchPlace::Middle)), (40, 410, 778));
    }

    #[test]
    fn the_strip_kept_free_follows_the_shelf_and_stays_inside_the_window_on_every_display() {
        use crate::model::DockShelf;
        let bounds = PxRect::new(0, 0, 1920, 1200);
        let mut settings = Settings::default();
        // A gap to the edge of 20 CSS pixels: the window is 160 and the strip 89, as the table of cases says.
        settings.dock.edge_gap = 20;
        let l = layout(bounds, bounds, true, 1.0, &settings);
        assert_eq!((l.dock.height(), l.dock_reserved.height()), (160, 89));
        // At the edge there is none, and the strip is the shelf alone.
        settings.dock.shelf = DockShelf::Edge;
        let l = layout(bounds, bounds, true, 1.0, &settings);
        assert_eq!((l.dock.height(), l.dock_reserved.height()), (136, 63));
        // Every shelf, gap, place and scale, on a display of every size from the usual to hardly any: the strip is inside the window.
        for position in [DockPosition::Bottom, DockPosition::Left, DockPosition::Right] {
            for (shelf, gap) in [(DockShelf::Free, 0), (DockShelf::Free, 32), (DockShelf::Bare, 10), (DockShelf::Edge, 32)] {
                for scale in [1.0, 1.25, 1.875, 2.0, 3.0] {
                    for bounds in [bounds, PxRect::new(0, 0, 640, 360), PxRect::new(0, 0, 200, 60)] {
                        settings.dock.position = position;
                        (settings.dock.shelf, settings.dock.edge_gap) = (shelf, gap);
                        let l = layout(bounds, bounds, true, scale, &settings);
                        assert!(l.dock.covers(&l.dock_reserved, 0), "{position:?} {shelf:?} {gap} at {scale} on {bounds:?}: {l:?}");
                    }
                }
            }
        }
    }

    #[test]
    fn the_dock_window_is_a_whole_number_of_pixels_at_187_5_percent() {
        let bounds = PxRect::new(0, 0, 3840, 2160);
        for size in 24..=96 {
            for position in [DockPosition::Bottom, DockPosition::Left] {
                let mut settings = Settings::default();
                (settings.dock.size, settings.dock.position) = (size, position);
                let l = layout(bounds, bounds, true, 1.875, &settings);
                let depth = f64::from(dock_geometry(&settings.dock).window_depth);
                let drawn = if position.is_upright() { l.dock.width() } else { l.dock.height() };
                assert_eq!(f64::from(drawn), depth * 1.875, "size {size}, {position:?}: the window is {drawn} pixels for {depth} CSS pixels");
            }
        }
    }

    #[test]
    fn a_length_from_a_page_is_a_number_within_the_limit() {
        assert_eq!(css_len(5.5, 100.0), 5.5);
        assert_eq!(css_len(-5.5, 100.0), -5.5);
        assert_eq!(css_len(0.0, 100.0), 0.0);
        assert_eq!(css_len(100.0, 100.0), 100.0);
        assert_eq!(css_len(100.5, 100.0), 100.0);
        assert_eq!(css_len(-100.5, 100.0), -100.0);
    }

    #[test]
    fn a_length_that_is_not_a_number_is_nothing() {
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(css_len(value, 32768.0), 0.0, "{value}");
        }
    }

    #[test]
    fn a_huge_length_stops_at_the_limit() {
        assert_eq!(css_len(1e300, 32768.0), 32768.0);
        assert_eq!(css_len(-1e300, 32768.0), -32768.0);
        assert_eq!(css_len(f64::MAX, 128.0), 128.0);
        assert_eq!(css_len(f64::MIN, 128.0), -128.0);
        assert_eq!(css_len(f64::MIN_POSITIVE, 128.0), f64::MIN_POSITIVE);
    }

    #[test]
    fn a_limit_that_makes_no_sense_does_not_panic() {
        // `f64::clamp` panics when its bounds are the wrong way round or not numbers.
        assert_eq!(css_len(7.0, -10.0), 7.0);
        assert_eq!(css_len(70.0, -10.0), 10.0);
        assert_eq!(css_len(7.0, f64::NAN), 0.0);
        assert_eq!(css_len(7.0, f64::INFINITY), 7.0);
        assert_eq!(css_len(f64::NAN, f64::NAN), 0.0);
        assert_eq!(css_len(-1e300, 0.0), 0.0);
    }

    #[test]
    fn the_largest_length_still_adds_to_a_position_without_overflow() {
        // What `Panels::open` does: a position on the virtual screen plus the page's number in pixels.
        let scale = 4.0;
        let widest = px(css_len(1e300, 32768.0), scale);
        assert_eq!(widest, 131_072);
        assert!(widest.checked_add(i32::from(i16::MAX) * 4).is_some());
        assert_eq!(px(css_len(f64::NAN, 32768.0), scale), 0);
    }

    #[test]
    fn a_second_display_keeps_its_own_origin() {
        let bounds = PxRect::new(1920, -200, 1920 + 2560, 1240);
        let l = layout(bounds, bounds, true, 1.0, &Settings::default());
        assert_eq!((l.bar.left, l.bar.top, l.bar.right, l.bar.bottom), (1920, -200, 4480, -172));
        assert_eq!((l.dock.left, l.dock.bottom), (1920, 1240));
    }
}
