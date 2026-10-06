//! Splitting the main terminal area into terminal | splitter | viewer
//! (spec §4.1). Pure, applied after the taffy pass.

use noriba_gallery::primitives::Rect;

pub const VIEWER_SPLITTER_PX: f32 = 8.0;
pub const VIEWER_MIN_PX: f32 = 320.0;
pub const TERMINAL_MIN_PX: f32 = 320.0;
/// Below this viewer width the viewer is hidden rather than squeezed.
const VIEWER_HIDE_BELOW_PX: f32 = 120.0;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViewerSplit {
    pub terminal: Rect,
    pub splitter: Rect,
    pub viewer: Rect,
}

pub fn split_main_area(area: Rect, ratio: f32) -> Option<ViewerSplit> {
    let usable = area.width - VIEWER_SPLITTER_PX;
    if usable < TERMINAL_MIN_PX + VIEWER_HIDE_BELOW_PX {
        return None;
    }
    let wanted_viewer = (usable * ratio.clamp(0.0, 1.0)).round();
    let max_viewer = usable - TERMINAL_MIN_PX;
    let viewer_w = wanted_viewer
        .max(VIEWER_MIN_PX.min(max_viewer))
        .min(max_viewer);
    let terminal_w = usable - viewer_w;
    let terminal = Rect::new(area.x, area.y, terminal_w, area.height);
    let splitter = Rect::new(area.x + terminal_w, area.y, VIEWER_SPLITTER_PX, area.height);
    let viewer = Rect::new(
        splitter.x + VIEWER_SPLITTER_PX,
        area.y,
        viewer_w,
        area.height,
    );
    Some(ViewerSplit {
        terminal,
        splitter,
        viewer,
    })
}

/// Ratio that puts the splitter's centre at `x`.
pub fn ratio_for_drag(area: Rect, x: f32) -> f32 {
    let usable = (area.width - VIEWER_SPLITTER_PX).max(1.0);
    let viewer_w = area.x + area.width - (x + VIEWER_SPLITTER_PX / 2.0);
    (viewer_w / usable).clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(w: f32) -> Rect {
        Rect::new(100.0, 50.0, w, 400.0)
    }

    #[test]
    fn half_split_puts_the_splitter_in_the_middle() {
        let s = split_main_area(area(1008.0), 0.5).unwrap();
        assert_eq!(s.terminal.x, 100.0);
        assert_eq!(s.terminal.width, 500.0);
        assert_eq!(s.splitter.x, 600.0);
        assert_eq!(s.splitter.width, VIEWER_SPLITTER_PX);
        assert_eq!(s.viewer.x, 608.0);
        assert_eq!(s.viewer.width, 500.0);
        assert_eq!(s.viewer.height, 400.0);
    }

    #[test]
    fn extreme_ratios_keep_both_minimums() {
        let s = split_main_area(area(1000.0), 0.95).unwrap();
        assert!(s.terminal.width >= TERMINAL_MIN_PX);
        let s = split_main_area(area(1000.0), 0.05).unwrap();
        assert!(s.viewer.width >= VIEWER_MIN_PX);
    }

    #[test]
    fn narrow_area_shrinks_the_viewer_first_and_never_overlaps() {
        let s = split_main_area(area(600.0), 0.5).unwrap();
        assert!(s.terminal.width >= TERMINAL_MIN_PX, "{s:?}");
        assert!(s.viewer.x >= s.terminal.x + s.terminal.width + VIEWER_SPLITTER_PX - 0.01);
        assert!(s.viewer.x + s.viewer.width <= 700.0 + 0.01);
    }

    #[test]
    fn too_narrow_area_hides_the_viewer() {
        assert!(split_main_area(area(400.0), 0.5).is_none());
    }

    #[test]
    fn drag_ratio_round_trips_with_the_split() {
        let a = area(1008.0);
        let r = ratio_for_drag(a, 600.0 + VIEWER_SPLITTER_PX / 2.0);
        assert!((r - 0.5).abs() < 0.01, "{r}");
    }
}
