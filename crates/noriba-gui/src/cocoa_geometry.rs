//! Pure conversions between the persisted `[window]` geometry
//! (`noriba_config::settings::WindowGeometry`) and Cocoa window frames
//! (v0.5.0-mac.4 D2, spec §3-2 / §3-3).
//!
//! Compiled on every target so the math is unit-tested on Windows hosts
//! too (spec §6-1); only `platform/macos` calls it at runtime.
//!
//! Coordinate systems:
//! - Cocoa global screen space (`NSWindow.frame`, `NSScreen.visibleFrame`):
//!   points, origin at the primary screen's bottom-left corner, y up.
//! - `[window]` on macOS: points, origin at the primary screen's top-left
//!   corner, y down — the same orientation as the Windows values (which
//!   are physical pixels in virtual-screen space). The conversion is
//!   `y_top = primary_height − (y + h)`, where the primary screen is
//!   `NSScreen.screens[0]` (the one holding the menu bar).

use noriba_config::settings::{WindowGeometry, WindowShowState};

/// A rectangle in Cocoa global screen space (points, bottom-left origin).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CocoaFrame {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl CocoaFrame {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    /// Finite coordinates and a positive size.
    fn is_valid(self) -> bool {
        [self.x, self.y, self.width, self.height]
            .iter()
            .all(|v| v.is_finite())
            && self.width > 0.0
            && self.height > 0.0
    }

    /// Width and height of the overlap with `other`; zero when disjoint.
    fn overlap(self, other: CocoaFrame) -> (f64, f64) {
        let w = (self.x + self.width).min(other.x + other.width) - self.x.max(other.x);
        let h = (self.y + self.height).min(other.y + other.height) - self.y.max(other.y);
        (w.max(0.0), h.max(0.0))
    }
}

/// How much of a saved frame (per axis, points) must overlap some
/// screen's visible frame for it to count as reachable: enough to see
/// and grab the window. A window smaller than this only needs to be
/// fully visible.
pub const MIN_VISIBLE_OVERLAP_PT: f64 = 48.0;

/// Cocoa frame → persisted `[window]` values (rounded to whole points).
pub fn frame_to_geometry(
    frame: CocoaFrame,
    primary_height: f64,
    show_state: WindowShowState,
) -> WindowGeometry {
    WindowGeometry {
        normal_x: frame.x.round() as i32,
        normal_y: (primary_height - (frame.y + frame.height)).round() as i32,
        normal_width: frame.width.round() as i32,
        normal_height: frame.height.round() as i32,
        show_state,
    }
}

/// Persisted `[window]` values → Cocoa frame (the inverse of
/// [`frame_to_geometry`]; `show_state` is not part of the frame).
pub fn geometry_to_frame(geometry: &WindowGeometry, primary_height: f64) -> CocoaFrame {
    let height = f64::from(geometry.normal_height);
    CocoaFrame::new(
        f64::from(geometry.normal_x),
        primary_height - f64::from(geometry.normal_y) - height,
        f64::from(geometry.normal_width),
        height,
    )
}

/// Whether `frame` overlaps at least one of `visible_frames` by
/// [`MIN_VISIBLE_OVERLAP_PT`] on both axes. Degenerate frames (zero or
/// negative size, non-finite values — e.g. a hand-edited settings.toml)
/// are never reachable, mirroring the Windows v0.3.4 guard.
pub fn is_frame_reachable(frame: CocoaFrame, visible_frames: &[CocoaFrame]) -> bool {
    if !frame.is_valid() {
        return false;
    }
    let need_w = MIN_VISIBLE_OVERLAP_PT.min(frame.width);
    let need_h = MIN_VISIBLE_OVERLAP_PT.min(frame.height);
    visible_frames.iter().any(|screen| {
        let (w, h) = frame.overlap(*screen);
        w >= need_w && h >= need_h
    })
}

/// How `run_app` opens the window. `frame: None` is the first-run
/// default (1024×640 content, `-[NSWindow center]` on the main screen).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct RestorePlan {
    /// The saved normal frame to apply before the window is shown.
    pub frame: Option<CocoaFrame>,
    /// `zoom:` once the window is on screen (saved `Maximized`).
    pub zoom: bool,
}

/// Decide the launch frame from the saved `[window]` and the screens'
/// visible frames (spec §3-3). A saved frame no screen can show falls
/// back to the default and drops `Maximized`, like the Windows v0.3.4
/// primary-center fallback.
pub fn plan_window_restore(
    saved: Option<&WindowGeometry>,
    primary_height: f64,
    visible_frames: &[CocoaFrame],
) -> RestorePlan {
    let Some(saved) = saved else {
        return RestorePlan::default();
    };
    let frame = geometry_to_frame(saved, primary_height);
    if !is_frame_reachable(frame, visible_frames) {
        return RestorePlan::default();
    }
    RestorePlan {
        frame: Some(frame),
        zoom: saved.show_state == WindowShowState::Maximized,
    }
}

/// Where to move the live window after a display change leaves it where no
/// screen can show it (v0.5.0-mac.5a spec §2-5: unplugged display,
/// resolution / arrangement change). `visible_frames` are the screens'
/// visible frames in `NSScreen.screens` order, so the first is the primary
/// (menu-bar) screen.
///
/// `None` leaves the window alone: it is still reachable by the same
/// [`is_frame_reachable`] rule the launch restore uses, the current frame
/// is degenerate, or there is no usable primary screen. Otherwise the
/// window keeps its size, clamped to the primary's visible frame, and is
/// centred in it (rounded to whole points).
pub fn rescue_frame(current: CocoaFrame, visible_frames: &[CocoaFrame]) -> Option<CocoaFrame> {
    if !current.is_valid() || is_frame_reachable(current, visible_frames) {
        return None;
    }
    let primary = *visible_frames.first()?;
    if !primary.is_valid() {
        return None;
    }
    let width = current.width.min(primary.width);
    let height = current.height.min(primary.height);
    Some(CocoaFrame::new(
        (primary.x + (primary.width - width) / 2.0).round(),
        (primary.y + (primary.height - height) / 2.0).round(),
        width,
        height,
    ))
}

/// The state behind macOS `Window::geometry()` that AppKit does not
/// expose: the frame a zoom started from (`normal_*` of a Maximized
/// window) and the geometry native full screen started from (full screen
/// itself is never persisted, spec §1.3). Fed by the window-delegate
/// callbacks.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GeometryTracker {
    pre_zoom: Option<CocoaFrame>,
    full_screen: Option<WindowGeometry>,
}

impl GeometryTracker {
    /// `windowShouldZoom:toFrame:` — the window is about to toggle zoom.
    /// When it is not zoomed yet, `current` is the normal frame; an
    /// un-zoom keeps the frame recorded when it zoomed.
    pub fn will_zoom(&mut self, current: CocoaFrame, currently_zoomed: bool) {
        if !currently_zoomed {
            self.pre_zoom = Some(current);
        }
    }

    /// `windowWillEnterFullScreen:` — freeze the geometry the window had
    /// before full screen. A repeated call keeps the first snapshot.
    pub fn will_enter_full_screen(
        &mut self,
        current: CocoaFrame,
        zoomed: bool,
        primary_height: f64,
    ) {
        if self.full_screen.is_none() {
            self.full_screen = Some(self.live_geometry(current, zoomed, primary_height));
        }
    }

    /// `windowDidExitFullScreen:` / `windowDidFailToEnterFullScreen:`.
    pub fn did_exit_full_screen(&mut self) {
        self.full_screen = None;
    }

    /// The `[window]` value to persist right now.
    pub fn geometry(
        &self,
        current: CocoaFrame,
        zoomed: bool,
        primary_height: f64,
    ) -> WindowGeometry {
        match &self.full_screen {
            Some(snapshot) => snapshot.clone(),
            None => self.live_geometry(current, zoomed, primary_height),
        }
    }

    fn live_geometry(
        &self,
        current: CocoaFrame,
        zoomed: bool,
        primary_height: f64,
    ) -> WindowGeometry {
        if zoomed {
            frame_to_geometry(
                self.pre_zoom.unwrap_or(current),
                primary_height,
                WindowShowState::Maximized,
            )
        } else {
            frame_to_geometry(current, primary_height, WindowShowState::Normal)
        }
    }
}

#[cfg(test)]
mod tests {
    use noriba_config::settings::{WindowGeometry, WindowShowState};

    use super::*;

    /// A 1440×900 primary display (menu bar 25 pt, no Dock).
    const PRIMARY_H: f64 = 900.0;

    fn primary_visible() -> CocoaFrame {
        CocoaFrame::new(0.0, 0.0, 1440.0, 875.0)
    }

    /// A 1920×1080 display arranged above the primary one.
    fn upper_visible() -> CocoaFrame {
        CocoaFrame::new(0.0, 900.0, 1920.0, 1080.0)
    }

    fn geometry(x: i32, y: i32, w: i32, h: i32, show_state: WindowShowState) -> WindowGeometry {
        WindowGeometry {
            normal_x: x,
            normal_y: y,
            normal_width: w,
            normal_height: h,
            show_state,
        }
    }

    #[test]
    fn frame_to_geometry_flips_y_against_the_primary_height() {
        // Bottom edge at y = 160, 640 tall → top edge 100 pt below the
        // primary screen's top: y_top = 900 − (160 + 640).
        let g = frame_to_geometry(
            CocoaFrame::new(100.0, 160.0, 1024.0, 640.0),
            PRIMARY_H,
            WindowShowState::Normal,
        );
        assert_eq!(g, geometry(100, 100, 1024, 640, WindowShowState::Normal));
    }

    #[test]
    fn geometry_to_frame_is_the_inverse() {
        let g = geometry(100, 100, 1024, 640, WindowShowState::Maximized);
        let frame = geometry_to_frame(&g, PRIMARY_H);
        assert_eq!(frame, CocoaFrame::new(100.0, 160.0, 1024.0, 640.0));
        assert_eq!(
            frame_to_geometry(frame, PRIMARY_H, WindowShowState::Maximized),
            g
        );
    }

    #[test]
    fn frame_to_geometry_rounds_fractional_points() {
        let g = frame_to_geometry(
            CocoaFrame::new(100.4, 160.4, 1023.6, 639.6),
            PRIMARY_H,
            WindowShowState::Normal,
        );
        // y_top = 900 − (160.4 + 639.6) = 100.0
        assert_eq!(g, geometry(100, 100, 1024, 640, WindowShowState::Normal));
    }

    #[test]
    fn a_window_on_a_display_above_the_primary_has_a_negative_top() {
        let frame = CocoaFrame::new(200.0, 1200.0, 800.0, 600.0);
        let g = frame_to_geometry(frame, PRIMARY_H, WindowShowState::Normal);
        assert_eq!(g.normal_y, -900);
        assert_eq!(geometry_to_frame(&g, PRIMARY_H), frame);
        assert!(is_frame_reachable(
            frame,
            &[primary_visible(), upper_visible()]
        ));
    }

    #[test]
    fn a_window_on_a_taller_display_left_of_the_primary_round_trips_and_restores_there() {
        // A 1920×1200 display to the left of the primary, top edges
        // aligned, so its Cocoa frame has negative x and negative y
        // (-1920, -300). Its height differs from the primary's on purpose:
        // the conversion must use the primary height (`NSScreen.screens[0]`,
        // origin 0,0), never the height of the screen the window is on or
        // of `mainScreen` (the key window's screen).
        let left_visible = CocoaFrame::new(-1920.0, -300.0, 1920.0, 1175.0);
        let screens = [primary_visible(), left_visible];
        let frame = CocoaFrame::new(-1500.0, -200.0, 800.0, 600.0);

        // y_top = 900 − (−200 + 600) = 500.
        let g = frame_to_geometry(frame, PRIMARY_H, WindowShowState::Maximized);
        assert_eq!(
            g,
            geometry(-1500, 500, 800, 600, WindowShowState::Maximized)
        );
        // Using the secondary's own height (1200) would land elsewhere.
        assert_ne!(
            frame_to_geometry(frame, 1200.0, WindowShowState::Maximized).normal_y,
            500
        );
        // Exact round trip.
        assert_eq!(geometry_to_frame(&g, PRIMARY_H), frame);

        // Reachable only thanks to the secondary display...
        assert!(is_frame_reachable(frame, &screens));
        assert!(!is_frame_reachable(frame, &[primary_visible()]));
        // ...so it is restored there (zoom kept), and falls back to the
        // default once that display is gone.
        assert_eq!(
            plan_window_restore(Some(&g), PRIMARY_H, &screens),
            RestorePlan {
                frame: Some(frame),
                zoom: true,
            }
        );
        assert_eq!(
            plan_window_restore(Some(&g), PRIMARY_H, &[primary_visible()]),
            RestorePlan::default()
        );

        // Same for the display above the primary (negative `normal_y`).
        let upper = CocoaFrame::new(200.0, 1200.0, 800.0, 600.0);
        let g_upper = frame_to_geometry(upper, PRIMARY_H, WindowShowState::Normal);
        assert_eq!(
            plan_window_restore(
                Some(&g_upper),
                PRIMARY_H,
                &[primary_visible(), upper_visible()]
            ),
            RestorePlan {
                frame: Some(upper),
                zoom: false,
            }
        );
    }

    #[test]
    fn a_frame_inside_the_primary_visible_area_is_reachable() {
        let frame = CocoaFrame::new(100.0, 160.0, 1024.0, 640.0);
        assert!(is_frame_reachable(frame, &[primary_visible()]));
    }

    #[test]
    fn a_far_off_screen_frame_is_not_reachable() {
        let frame = CocoaFrame::new(99_999.0, 99_999.0, 1024.0, 640.0);
        assert!(!is_frame_reachable(
            frame,
            &[primary_visible(), upper_visible()]
        ));
    }

    #[test]
    fn a_sliver_of_overlap_is_not_enough() {
        // Only 20 pt of the window's width is on the primary display.
        let frame = CocoaFrame::new(1420.0, 100.0, 1024.0, 640.0);
        assert!(!is_frame_reachable(frame, &[primary_visible()]));
        // With 48 pt on screen it counts.
        let frame = CocoaFrame::new(1392.0, 100.0, 1024.0, 640.0);
        assert!(is_frame_reachable(frame, &[primary_visible()]));
    }

    #[test]
    fn a_small_window_fully_on_screen_is_reachable() {
        let frame = CocoaFrame::new(10.0, 10.0, 30.0, 30.0);
        assert!(is_frame_reachable(frame, &[primary_visible()]));
    }

    #[test]
    fn degenerate_frames_and_no_screens_are_not_reachable() {
        let screens = [primary_visible()];
        assert!(!is_frame_reachable(
            CocoaFrame::new(0.0, 0.0, 0.0, 640.0),
            &screens
        ));
        assert!(!is_frame_reachable(
            CocoaFrame::new(0.0, 0.0, 800.0, -1.0),
            &screens
        ));
        assert!(!is_frame_reachable(
            CocoaFrame::new(f64::NAN, 0.0, 800.0, 600.0),
            &screens
        ));
        assert!(!is_frame_reachable(
            CocoaFrame::new(0.0, 0.0, 800.0, 600.0),
            &[]
        ));
    }

    #[test]
    fn no_saved_geometry_uses_the_centered_default() {
        let plan = plan_window_restore(None, PRIMARY_H, &[primary_visible()]);
        assert_eq!(plan, RestorePlan::default());
        assert_eq!(plan.frame, None);
        assert!(!plan.zoom);
    }

    #[test]
    fn on_screen_normal_geometry_restores_its_frame() {
        let g = geometry(100, 100, 1024, 640, WindowShowState::Normal);
        let plan = plan_window_restore(Some(&g), PRIMARY_H, &[primary_visible()]);
        assert_eq!(
            plan.frame,
            Some(CocoaFrame::new(100.0, 160.0, 1024.0, 640.0))
        );
        assert!(!plan.zoom);
    }

    #[test]
    fn on_screen_maximized_geometry_restores_the_normal_frame_then_zooms() {
        let g = geometry(100, 100, 1024, 640, WindowShowState::Maximized);
        let plan = plan_window_restore(Some(&g), PRIMARY_H, &[primary_visible()]);
        assert_eq!(
            plan.frame,
            Some(CocoaFrame::new(100.0, 160.0, 1024.0, 640.0))
        );
        assert!(plan.zoom);
    }

    #[test]
    fn off_screen_geometry_falls_back_to_the_default_without_zoom() {
        let g = geometry(99_999, 99_999, 1024, 640, WindowShowState::Maximized);
        assert_eq!(
            plan_window_restore(Some(&g), PRIMARY_H, &[primary_visible()]),
            RestorePlan::default()
        );
        let zero = geometry(100, 100, 0, 0, WindowShowState::Normal);
        assert_eq!(
            plan_window_restore(Some(&zero), PRIMARY_H, &[primary_visible()]),
            RestorePlan::default()
        );
    }

    #[test]
    fn tracker_reports_a_plain_window_as_normal() {
        let tracker = GeometryTracker::default();
        let frame = CocoaFrame::new(100.0, 160.0, 1024.0, 640.0);
        assert_eq!(
            tracker.geometry(frame, false, PRIMARY_H),
            geometry(100, 100, 1024, 640, WindowShowState::Normal)
        );
    }

    #[test]
    fn tracker_reports_a_zoomed_window_with_its_pre_zoom_frame() {
        let mut tracker = GeometryTracker::default();
        let normal = CocoaFrame::new(100.0, 160.0, 1024.0, 640.0);
        let zoomed = primary_visible();
        tracker.will_zoom(normal, false);
        assert_eq!(
            tracker.geometry(zoomed, true, PRIMARY_H),
            geometry(100, 100, 1024, 640, WindowShowState::Maximized)
        );
        // Un-zooming (will_zoom while zoomed) keeps the recorded frame.
        tracker.will_zoom(zoomed, true);
        assert_eq!(
            tracker.geometry(zoomed, true, PRIMARY_H),
            geometry(100, 100, 1024, 640, WindowShowState::Maximized)
        );
        // Back to normal: the live frame wins again.
        assert_eq!(
            tracker.geometry(normal, false, PRIMARY_H),
            geometry(100, 100, 1024, 640, WindowShowState::Normal)
        );
    }

    #[test]
    fn tracker_falls_back_to_the_current_frame_when_zoomed_without_a_record() {
        let tracker = GeometryTracker::default();
        let zoomed = primary_visible();
        assert_eq!(
            tracker.geometry(zoomed, true, PRIMARY_H),
            frame_to_geometry(zoomed, PRIMARY_H, WindowShowState::Maximized)
        );
    }

    #[test]
    fn tracker_never_reports_full_screen() {
        let mut tracker = GeometryTracker::default();
        let normal = CocoaFrame::new(100.0, 160.0, 1024.0, 640.0);
        let screen = CocoaFrame::new(0.0, 0.0, 1440.0, 900.0);
        tracker.will_enter_full_screen(normal, false, PRIMARY_H);
        // While full screen, the pre-full-screen geometry is reported.
        assert_eq!(
            tracker.geometry(screen, true, PRIMARY_H),
            geometry(100, 100, 1024, 640, WindowShowState::Normal)
        );
        // A second will-enter (should not happen) does not overwrite it.
        tracker.will_enter_full_screen(screen, true, PRIMARY_H);
        assert_eq!(
            tracker.geometry(screen, true, PRIMARY_H),
            geometry(100, 100, 1024, 640, WindowShowState::Normal)
        );
        tracker.did_exit_full_screen();
        assert_eq!(
            tracker.geometry(normal, false, PRIMARY_H),
            geometry(100, 100, 1024, 640, WindowShowState::Normal)
        );
    }

    #[test]
    fn full_screen_entered_from_zoom_is_remembered_as_maximized() {
        let mut tracker = GeometryTracker::default();
        let normal = CocoaFrame::new(100.0, 160.0, 1024.0, 640.0);
        tracker.will_zoom(normal, false);
        tracker.will_enter_full_screen(primary_visible(), true, PRIMARY_H);
        assert_eq!(
            tracker.geometry(CocoaFrame::new(0.0, 0.0, 1440.0, 900.0), true, PRIMARY_H),
            geometry(100, 100, 1024, 640, WindowShowState::Maximized)
        );
    }

    #[test]
    fn rescue_leaves_a_reachable_window_alone() {
        let frame = CocoaFrame::new(100.0, 160.0, 1024.0, 640.0);
        assert_eq!(rescue_frame(frame, &[primary_visible()]), None);
        // Reachable only through the second display: still left alone.
        let upper = CocoaFrame::new(200.0, 1200.0, 800.0, 600.0);
        assert_eq!(
            rescue_frame(upper, &[primary_visible(), upper_visible()]),
            None
        );
    }

    #[test]
    fn rescue_centres_a_window_from_an_unplugged_display_on_the_primary() {
        // The window sat on the display above the primary, which is gone.
        let upper = CocoaFrame::new(200.0, 1200.0, 800.0, 600.0);
        let target = rescue_frame(upper, &[primary_visible()]).expect("must move");
        // x = (1440 − 800) / 2 = 320; y = (875 − 600) / 2 = 137.5 → 138.
        assert_eq!(target, CocoaFrame::new(320.0, 138.0, 800.0, 600.0));
        assert!(is_frame_reachable(target, &[primary_visible()]));
    }

    #[test]
    fn rescue_targets_the_primary_not_a_larger_second_display() {
        // Off both displays: the primary (first entry, the menu-bar screen)
        // wins over the larger upper display.
        let lost = CocoaFrame::new(99_999.0, 99_999.0, 800.0, 600.0);
        let target = rescue_frame(lost, &[primary_visible(), upper_visible()]).expect("must move");
        assert_eq!(target, CocoaFrame::new(320.0, 138.0, 800.0, 600.0));
    }

    #[test]
    fn rescue_honours_a_visible_frame_offset_by_the_dock() {
        // Dock at the bottom: the primary's visible frame starts at y = 70.
        let primary = CocoaFrame::new(0.0, 70.0, 1440.0, 805.0);
        let lost = CocoaFrame::new(-5000.0, 100.0, 800.0, 600.0);
        let target = rescue_frame(lost, &[primary]).expect("must move");
        // y = 70 + (805 − 600) / 2 = 172.5 → 173.
        assert_eq!(target, CocoaFrame::new(320.0, 173.0, 800.0, 600.0));
    }

    #[test]
    fn rescue_clamps_a_window_larger_than_the_primary() {
        let huge = CocoaFrame::new(99_999.0, 0.0, 2560.0, 1440.0);
        let target = rescue_frame(huge, &[primary_visible()]).expect("must move");
        assert_eq!(target, primary_visible());
    }

    #[test]
    fn rescue_moves_a_window_left_with_only_a_sliver_on_screen() {
        // 20 pt of width on the primary — below MIN_VISIBLE_OVERLAP_PT.
        let sliver = CocoaFrame::new(1420.0, 100.0, 1024.0, 640.0);
        let target = rescue_frame(sliver, &[primary_visible()]).expect("must move");
        // x = (1440 − 1024) / 2 = 208; y = (875 − 640) / 2 = 117.5 → 118.
        assert_eq!(target, CocoaFrame::new(208.0, 118.0, 1024.0, 640.0));
    }

    #[test]
    fn rescue_does_nothing_without_a_usable_primary_or_frame() {
        let lost = CocoaFrame::new(99_999.0, 99_999.0, 800.0, 600.0);
        assert_eq!(rescue_frame(lost, &[]), None, "no screens");
        assert_eq!(
            rescue_frame(lost, &[CocoaFrame::new(0.0, 0.0, 0.0, 0.0)]),
            None,
            "degenerate primary"
        );
        assert_eq!(
            rescue_frame(
                CocoaFrame::new(f64::NAN, 0.0, 800.0, 600.0),
                &[primary_visible()]
            ),
            None,
            "degenerate current frame"
        );
        assert_eq!(
            rescue_frame(
                CocoaFrame::new(99_999.0, 0.0, 0.0, 600.0),
                &[primary_visible()]
            ),
            None,
            "zero-width current frame"
        );
    }

    /// Review Focus: sleep/wake and lid open/close deliver several
    /// `applicationDidChangeScreenParameters:` in a row. Once a rescue has
    /// moved the window, the new frame is reachable, so every further
    /// notification with the same screens is a no-op (the window is not
    /// nudged again and again).
    #[test]
    fn rescue_is_idempotent() {
        let docked = CocoaFrame::new(0.0, 70.0, 1440.0, 805.0);
        let cases = [
            (
                CocoaFrame::new(200.0, 1200.0, 800.0, 600.0),
                vec![primary_visible()],
            ),
            (
                CocoaFrame::new(99_999.0, 99_999.0, 800.0, 600.0),
                vec![primary_visible(), upper_visible()],
            ),
            (
                CocoaFrame::new(99_999.0, 0.0, 2560.0, 1440.0),
                vec![primary_visible()],
            ),
            (
                CocoaFrame::new(1420.0, 100.0, 1024.0, 640.0),
                vec![primary_visible()],
            ),
            (CocoaFrame::new(-5000.0, 100.0, 800.0, 600.0), vec![docked]),
            // Odd sizes: the centring rounds, and the result must still be
            // a fixed point.
            (
                CocoaFrame::new(-9000.0, 3.0, 801.0, 599.0),
                vec![CocoaFrame::new(0.0, 25.0, 1511.0, 857.0)],
            ),
        ];
        for (lost, screens) in cases {
            let moved = rescue_frame(lost, &screens).expect("the first notification moves it");
            assert!(is_frame_reachable(moved, &screens), "{lost:?} -> {moved:?}");
            for _ in 0..3 {
                assert_eq!(
                    rescue_frame(moved, &screens),
                    None,
                    "{lost:?} -> {moved:?} must stay put on later notifications"
                );
            }
        }
    }
}
